use crate::clock;
use crate::error::{IntendError, Result};
use crate::mirror::{DayData, Mirror};
use rusqlite::{params, Connection, OptionalExtension, Params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use uuid::Uuid;

const SCHEMA_V1: &str = include_str!("../../docs/schema-v1.sql");
const SCHEMA_V2: &str = include_str!("../../docs/schema-v2.sql");
const SCHEMA_VERSION: i64 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Thought {
    pub id: String,
    pub local_day: String,
    pub captured_ms: i64,
    pub offset_minutes: i32,
    pub body: String,
    pub clock: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub surface: String,
    pub local_day: String,
    pub id: String,
    pub started_ms: i64,
    pub offset_minutes: i32,
    pub body: String,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckIn {
    pub id: String,
    pub local_day: String,
    pub at_ms: i64,
    pub offset_minutes: i32,
    pub answer: String,
    pub note: Option<String>,
    pub clock: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DayRecord {
    pub local_day: String,
    pub intention: Option<String>,
    pub reflection: Option<String>,
    pub closed_ms: Option<i64>,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayView {
    pub local_day: String,
    pub today: String,
    pub label: String,
    pub intention: Option<String>,
    pub reflection: Option<String>,
    pub closed: bool,
    pub thoughts: Vec<Thought>,
    pub check_ins: Vec<CheckIn>,
    pub previous_day: Option<String>,
    pub next_day: Option<String>,
    pub capture_draft: Option<Draft>,
    pub intention_draft: Option<Draft>,
    pub reflection_draft: Option<Draft>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub today: String,
    pub offset_minutes: i32,
    pub now_ms: i64,
    pub day: DayView,
    pub strip_intention: Option<String>,
    pub day_closed: bool,
    pub marked_days: Vec<String>,
}

type WriteJob = Box<dyn FnOnce(&WriterState) + Send>;

pub struct Store {
    inner: Arc<StoreInner>,
    writer: Sender<WriteJob>,
}

struct StoreInner {
    conn: Mutex<Connection>,
    path: Option<PathBuf>,
    mirror: Mutex<Option<Mirror>>,
    pending_jobs: Mutex<BTreeMap<u64, String>>,
    next_job_id: AtomicU64,
}

struct WriterState {
    inner: Arc<StoreInner>,
    /// Draft ids that were committed, discarded or deleted. A late save carrying
    /// one of these ids must not insert it again as a fresh draft.
    tombstones: Mutex<HashSet<String>>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
            crate::privacy::restrict_dir(parent)?;
        }
        let existed = path.exists() && path.metadata().map(|m| m.len() > 0).unwrap_or(false);
        let mut conn = Connection::open(path).map_err(|_| IntendError::CorruptDatabase)?;
        apply_pragmas(&conn)?;
        migrate(&mut conn, path, existed)?;
        integrity_ok(&conn)?;
        crate::privacy::restrict_db(path)?;
        Self::with_connection(conn, Some(path.to_path_buf()))
    }

    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        apply_pragmas(&conn)?;
        migrate(&mut conn, Path::new(":memory:"), false)?;
        Self::with_connection(conn, None)
    }

    fn with_connection(conn: Connection, path: Option<PathBuf>) -> Result<Self> {
        let inner = Arc::new(StoreInner {
            conn: Mutex::new(conn),
            path,
            mirror: Mutex::new(None),
            pending_jobs: Mutex::new(BTreeMap::new()),
            next_job_id: AtomicU64::new(0),
        });
        let (writer, jobs) = mpsc::channel::<WriteJob>();
        let thread_inner = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("intend-writer".into())
            .spawn(move || {
                let state = WriterState {
                    inner: thread_inner,
                    tombstones: Mutex::new(HashSet::new()),
                };
                while let Ok(job) = jobs.recv() {
                    job(&state);
                }
            })?;
        Ok(Self { inner, writer })
    }

    /// Attach the markdown mirror; every committed day change then rewrites that day's file.
    pub fn with_mirror(self, mirror: Mirror) -> Self {
        *self.inner.mirror.lock().unwrap_or_else(|e| e.into_inner()) = Some(mirror);
        self
    }

    #[cfg(test)]
    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.inner.lock()
    }

    pub fn snapshot(&self, selected: Option<&str>) -> Result<Snapshot> {
        self.inner.snapshot(selected)
    }

    #[cfg(test)]
    fn snapshot_for(&self, selected: Option<&str>, today: &str) -> Result<Snapshot> {
        self.inner.snapshot_for(selected, today)
    }

    pub fn day_view(&self, local_day: &str) -> Result<DayView> {
        self.inner.day_view(local_day)
    }

    pub fn save_draft(
        &self,
        surface: &str,
        local_day: Option<&str>,
        body: &str,
        existing_id: Option<&str>,
    ) -> Result<Option<Draft>> {
        let surface = surface.to_string();
        let local_day = local_day.map(str::to_string);
        let body = body.to_string();
        let existing_id = existing_id.map(str::to_string);
        let label = format!("save_draft({surface})");
        self.submit(&label, move |state| {
            state.save_draft(
                &surface,
                local_day.as_deref(),
                &body,
                existing_id.as_deref(),
            )
        })
    }

    pub fn discard_draft(&self, surface: &str, id: Option<&str>) -> Result<()> {
        let surface = surface.to_string();
        let id = id.map(str::to_string);
        let label = format!("discard_draft({surface})");
        self.submit(&label, move |state| {
            state.discard_draft(&surface, id.as_deref())
        })
    }

    pub fn commit_thought(&self, draft_id: &str, body: &str, day: Option<&str>) -> Result<Thought> {
        let draft_id = draft_id.to_string();
        let body = body.to_string();
        let day = day.map(str::to_string);
        self.submit("commit_thought", move |state| {
            state.commit_thought(&draft_id, &body, day.as_deref())
        })
    }

    pub fn set_intention(&self, local_day: &str, intention: &str) -> Result<DayView> {
        let local_day = local_day.to_string();
        let intention = intention.to_string();
        self.submit("set_intention", move |state| {
            state.set_intention(&local_day, &intention)
        })
    }

    pub fn set_reflection(&self, local_day: &str, reflection: Option<&str>) -> Result<DayView> {
        let local_day = local_day.to_string();
        let reflection = reflection.map(str::to_string);
        self.submit("save_reflection", move |state| {
            state.set_reflection(&local_day, reflection.as_deref())
        })
    }

    pub fn close_day(&self, local_day: &str, reflection: Option<&str>) -> Result<DayView> {
        let local_day = local_day.to_string();
        let reflection = reflection.map(str::to_string);
        self.submit("close_day", move |state| {
            state.close_day(&local_day, reflection.as_deref())
        })
    }

    pub fn reopen_day(&self, local_day: &str) -> Result<DayView> {
        let local_day = local_day.to_string();
        self.submit("reopen_day", move |state| state.reopen_day(&local_day))
    }

    pub fn delete_thought(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.submit("delete_thought", move |state| state.delete_thought(&id))
    }

    pub fn delete_day(&self, local_day: &str) -> Result<()> {
        let local_day = local_day.to_string();
        self.submit("delete_day", move |state| state.delete_day(&local_day))
    }

    pub fn record_check_in(
        &self,
        id: &str,
        local_day: &str,
        at_ms: i64,
        offset_minutes: i32,
        answer: &str,
    ) -> Result<CheckIn> {
        let id = id.to_string();
        let local_day = local_day.to_string();
        let answer = answer.to_string();
        self.submit("record_check_in", move |state| {
            state.record_check_in(&id, &local_day, at_ms, offset_minutes, &answer)
        })
    }

    pub fn attach_check_in_note(&self, id: &str, note: Option<&str>) -> Result<CheckIn> {
        let id = id.to_string();
        let note = note.map(str::to_string);
        self.submit("attach_check_in_note", move |state| {
            state.attach_check_in_note(&id, note.as_deref())
        })
    }

    #[cfg(test)]
    pub fn check_ins_for(&self, local_day: &str) -> Result<Vec<CheckIn>> {
        let conn = self.lock()?;
        load_check_ins(&conn, local_day)
    }

    pub fn flush_note(&self) -> Result<()> {
        self.inner.flush_note()
    }

    /// Block until every write enqueued before the call has finished, or timeout.
    pub fn drain_writes(&self, timeout: Duration) -> bool {
        let (tx, rx) = mpsc::sync_channel(1);
        if self
            .writer
            .send(Box::new(move |_| {
                let _ = tx.send(());
            }))
            .is_err()
        {
            return false;
        }
        match rx.recv_timeout(timeout) {
            Ok(()) => true,
            Err(_) => {
                let pending = self.inner.pending_labels();
                let pending = if pending.is_empty() {
                    "none".to_string()
                } else {
                    pending.join(", ")
                };
                eprintln!("intend: timed out waiting for writes; pending jobs: {pending}");
                false
            }
        }
    }

    /// Run a small non-store write on the same ordered writer thread.
    #[cfg(test)]
    pub(crate) fn run_serialized<T, F>(&self, job: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T> + Send + 'static,
    {
        self.submit("run_serialized", move |_| job())
    }

    fn submit<T, F>(&self, label: &str, job: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&WriterState) -> Result<T> + Send + 'static,
    {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let id = self.inner.next_job_id.fetch_add(1, Ordering::SeqCst);
        self.inner
            .pending_jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, label.to_string());
        let inner = Arc::clone(&self.inner);
        if self
            .writer
            .send(Box::new(move |state| {
                let result = job(state);
                inner
                    .pending_jobs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                let _ = reply_tx.send(result);
            }))
            .is_err()
        {
            self.inner
                .pending_jobs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
            return Err(IntendError::Message("The store is unavailable.".into()));
        }
        reply_rx
            .recv()
            .map_err(|_| IntendError::Message("The store is unavailable.".into()))?
    }
}

impl StoreInner {
    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| IntendError::Message("The store is unavailable.".into()))
    }

    /// Call after a commit, with no connection guard held. Never fails the caller.
    fn sync_mirror(&self, days: &[String]) {
        let mirror = self.mirror.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mirror) = mirror.as_ref() {
            mirror.sync(days, |day| -> Result<DayData> {
                let conn = self.lock()?;
                Ok((
                    load_day(&conn, day)?,
                    load_thoughts(&conn, day)?,
                    load_check_ins(&conn, day)?,
                ))
            });
        }
    }

    fn pending_labels(&self) -> Vec<String> {
        self.pending_jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect()
    }

    fn snapshot(&self, selected: Option<&str>) -> Result<Snapshot> {
        self.snapshot_for(selected, &clock::today())
    }

    fn snapshot_for(&self, selected: Option<&str>, today: &str) -> Result<Snapshot> {
        let day_id = selected.unwrap_or(today);
        if !clock::is_iso_day(day_id) {
            return Err(IntendError::Message("Unknown day.".into()));
        }
        let day = self.day_view_for(day_id, today)?;
        let today_view = if day_id == today {
            day.clone()
        } else {
            self.day_view_for(today, today)?
        };
        let marked_days = {
            let conn = self.lock()?;
            load_marked_days(&conn)?
        };
        Ok(Snapshot {
            today: today.to_string(),
            offset_minutes: clock::offset_minutes(),
            now_ms: clock::now_ms(),
            strip_intention: today_view.intention.clone(),
            day_closed: today_view.closed,
            day,
            marked_days,
        })
    }

    fn day_view(&self, local_day: &str) -> Result<DayView> {
        self.day_view_for(local_day, &clock::today())
    }

    fn day_view_for(&self, local_day: &str, today: &str) -> Result<DayView> {
        let conn = self.lock()?;
        let record = load_day(&conn, local_day)?;
        let thoughts = load_thoughts(&conn, local_day)?;
        let check_ins = load_check_ins(&conn, local_day)?;
        let previous_day = adjacent_day(local_day, true);
        let next_day = adjacent_day(local_day, false);
        Ok(DayView {
            local_day: local_day.to_string(),
            today: today.to_string(),
            label: clock::format_day_label(local_day, today),
            intention: record.as_ref().and_then(|d| d.intention.clone()),
            reflection: record.as_ref().and_then(|d| d.reflection.clone()),
            closed: record.as_ref().and_then(|d| d.closed_ms).is_some(),
            thoughts,
            check_ins,
            previous_day,
            next_day,
            capture_draft: load_draft(&conn, "capture")?,
            intention_draft: load_draft(&conn, "intention")?,
            reflection_draft: load_draft(&conn, "reflection")?,
        })
    }

    fn flush_note(&self) -> Result<()> {
        let _ = self.path.as_ref();
        Ok(())
    }
}

impl WriterState {
    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.inner.lock()
    }

    fn sync_mirror(&self, days: &[String]) {
        self.inner.sync_mirror(days);
    }

    fn tombstone(&self, ids: impl IntoIterator<Item = String>) {
        let mut tombstones = self.tombstones.lock().unwrap_or_else(|e| e.into_inner());
        tombstones.extend(ids);
    }

    fn is_tombstoned(&self, id: &str) -> bool {
        self.tombstones
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(id)
    }

    fn save_draft(
        &self,
        surface: &str,
        local_day: Option<&str>,
        body: &str,
        existing_id: Option<&str>,
    ) -> Result<Option<Draft>> {
        validate_surface(surface)?;
        let requested_day = if surface == "capture" {
            None
        } else {
            let day = local_day.ok_or_else(|| IntendError::Message("Unknown day.".into()))?;
            if !clock::is_iso_day(day) {
                return Err(IntendError::Message("Unknown day.".into()));
            }
            Some(day.to_string())
        };
        let conn = self.lock()?;
        if body.is_empty() {
            if let Some(id) = existing_id {
                if let Some(day) = &requested_day {
                    let removed = collect_draft_ids(
                        &conn,
                        "SELECT id FROM drafts WHERE surface = ?1 AND id = ?2 AND local_day = ?3",
                        params![surface, id, day],
                    )?;
                    conn.execute(
                        "DELETE FROM drafts WHERE surface = ?1 AND id = ?2 AND local_day = ?3",
                        params![surface, id, day],
                    )?;
                    self.tombstone(removed);
                } else {
                    let removed = collect_draft_ids(
                        &conn,
                        "SELECT id FROM drafts WHERE surface = ?1 AND id = ?2",
                        params![surface, id],
                    )?;
                    conn.execute(
                        "DELETE FROM drafts WHERE surface = ?1 AND id = ?2",
                        params![surface, id],
                    )?;
                    self.tombstone(removed);
                }
            } else {
                let day = requested_day.clone().unwrap_or_else(clock::today);
                let removed = collect_draft_ids(
                    &conn,
                    "SELECT id FROM drafts WHERE surface = ?1 AND local_day = ?2",
                    params![surface, day],
                )?;
                conn.execute(
                    "DELETE FROM drafts WHERE surface = ?1 AND local_day = ?2",
                    params![surface, day],
                )?;
                self.tombstone(removed);
            }
            return Ok(None);
        }
        let now = clock::now_ms();
        let offset = clock::offset_minutes();
        let stored = load_draft(&conn, surface)?;
        if let Some(current) = stored {
            // The drafts table holds one row per surface. Capture keeps the day it
            // started on; for the other surfaces, keep a draft on another day and
            // skip drafting this one rather than destroying it.
            if surface != "capture" && requested_day.as_deref() != Some(current.local_day.as_str())
            {
                return Ok(None);
            }
            let id = existing_id.unwrap_or(&current.id);
            if current.id != id {
                return Err(IntendError::Message("This draft was replaced.".into()));
            }
            conn.execute(
                "UPDATE drafts SET body = ?1, updated_ms = ?2
                 WHERE surface = ?3 AND id = ?4 AND local_day = ?5",
                params![body, now, surface, id, current.local_day],
            )?;
            return load_draft(&conn, surface);
        }
        if let Some(id) = existing_id {
            if self.is_tombstoned(id) {
                return Ok(None);
            }
        }
        let insert_day = requested_day.unwrap_or_else(clock::today);
        let id = existing_id
            .map(str::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        conn.execute(
            "INSERT INTO drafts(surface, local_day, id, started_ms, offset_minutes, body, updated_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![surface, insert_day, id, now, offset, body, now],
        )?;
        load_draft(&conn, surface)
    }

    fn discard_draft(&self, surface: &str, id: Option<&str>) -> Result<()> {
        validate_surface(surface)?;
        let conn = self.lock()?;
        if let Some(id) = id {
            let removed = collect_draft_ids(
                &conn,
                "SELECT id FROM drafts WHERE surface = ?1 AND id = ?2",
                params![surface, id],
            )?;
            conn.execute(
                "DELETE FROM drafts WHERE surface = ?1 AND id = ?2",
                params![surface, id],
            )?;
            self.tombstone(removed);
        } else {
            let removed = collect_draft_ids(
                &conn,
                "SELECT id FROM drafts WHERE surface = ?1",
                params![surface],
            )?;
            conn.execute("DELETE FROM drafts WHERE surface = ?1", params![surface])?;
            self.tombstone(removed);
        }
        Ok(())
    }

    fn commit_thought(&self, draft_id: &str, body: &str, day: Option<&str>) -> Result<Thought> {
        if body.trim().is_empty() {
            return Err(IntendError::Message("A thought needs some text.".into()));
        }
        if let Some(day) = day {
            if !clock::is_iso_day(day) {
                return Err(IntendError::Message("Unknown day.".into()));
            }
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = clock::now_ms();
        let offset = clock::offset_minutes();
        // An explicit day comes from the day view's inline add and never touches
        // the capture draft. Capture sends no day: it resumes the draft's day or
        // falls back to today.
        let (local_day, captured_ms, offset, id, from_draft) = if let Some(day) = day {
            (day.to_string(), now, offset, draft_id.to_string(), false)
        } else if let Some(draft) = load_draft(&tx, "capture")? {
            if draft.id != draft_id {
                return Err(IntendError::Message("This draft was replaced.".into()));
            }
            (
                draft.local_day,
                draft.started_ms,
                draft.offset_minutes,
                draft.id,
                true,
            )
        } else {
            (clock::today(), now, offset, draft_id.to_string(), false)
        };
        tx.execute(
            "INSERT INTO days(local_day, updated_ms) VALUES (?1, ?2)
             ON CONFLICT(local_day) DO UPDATE SET updated_ms = excluded.updated_ms",
            params![local_day, now],
        )?;
        tx.execute(
            "INSERT INTO thoughts(id, local_day, captured_ms, offset_minutes, body)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO NOTHING",
            params![id, local_day, captured_ms, offset, body],
        )?;
        let stored: (String, String) = tx.query_row(
            "SELECT local_day, body FROM thoughts WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if stored != (local_day.clone(), body.to_string()) {
            return Err(IntendError::Message(
                "Couldn't save. Your text is still here.".into(),
            ));
        }
        if from_draft {
            tx.execute(
                "DELETE FROM drafts WHERE surface = 'capture' AND id = ?1",
                params![id],
            )?;
        }
        tx.commit()?;
        drop(conn);
        self.tombstone([id.clone()]);
        self.sync_mirror(std::slice::from_ref(&local_day));
        Ok(Thought {
            clock: clock::format_clock(&local_day, captured_ms, offset),
            id,
            local_day,
            captured_ms,
            offset_minutes: offset,
            body: body.to_string(),
        })
    }

    fn set_intention(&self, local_day: &str, intention: &str) -> Result<DayView> {
        if !clock::is_iso_day(local_day) {
            return Err(IntendError::Message("Unknown day.".into()));
        }
        let trimmed = intention.trim();
        if trimmed.is_empty() {
            return Err(IntendError::Message("An intention needs some text.".into()));
        }
        if trimmed.contains('\n') || trimmed.contains('\r') {
            return Err(IntendError::Message(
                "Keep the intention to one line.".into(),
            ));
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = clock::now_ms();
        tx.execute(
            "INSERT INTO days(local_day, intention, updated_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT(local_day) DO UPDATE SET intention = excluded.intention, updated_ms = excluded.updated_ms",
            params![local_day, trimmed, now],
        )?;
        let removed = collect_draft_ids(
            &tx,
            "SELECT id FROM drafts WHERE surface = 'intention' AND local_day = ?1",
            params![local_day],
        )?;
        tx.execute(
            "DELETE FROM drafts WHERE surface = 'intention' AND local_day = ?1",
            params![local_day],
        )?;
        tx.commit()?;
        drop(conn);
        self.tombstone(removed);
        self.sync_mirror(&[local_day.to_string()]);
        self.inner.day_view(local_day)
    }

    fn set_reflection(&self, local_day: &str, reflection: Option<&str>) -> Result<DayView> {
        if !clock::is_iso_day(local_day) {
            return Err(IntendError::Message("Unknown day.".into()));
        }
        let value = reflection.and_then(|text| {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = clock::now_ms();
        if let Some(text) = value.as_deref() {
            tx.execute(
                "INSERT INTO days(local_day, reflection, updated_ms) VALUES (?1, ?2, ?3)
                 ON CONFLICT(local_day) DO UPDATE SET reflection = excluded.reflection, updated_ms = excluded.updated_ms",
                params![local_day, text, now],
            )?;
        } else if load_day(&tx, local_day)?.is_some() {
            tx.execute(
                "UPDATE days SET reflection = NULL, updated_ms = ?1 WHERE local_day = ?2",
                params![now, local_day],
            )?;
            prune_empty_day(&tx, local_day)?;
        }
        let removed = collect_draft_ids(
            &tx,
            "SELECT id FROM drafts WHERE surface = 'reflection' AND local_day = ?1",
            params![local_day],
        )?;
        tx.execute(
            "DELETE FROM drafts WHERE surface = 'reflection' AND local_day = ?1",
            params![local_day],
        )?;
        tx.commit()?;
        drop(conn);
        self.tombstone(removed);
        self.sync_mirror(&[local_day.to_string()]);
        self.inner.day_view(local_day)
    }

    fn close_day(&self, local_day: &str, reflection: Option<&str>) -> Result<DayView> {
        if !clock::is_iso_day(local_day) {
            return Err(IntendError::Message("Unknown day.".into()));
        }
        let value = reflection.and_then(|text| {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = clock::now_ms();
        tx.execute(
            "INSERT INTO days(local_day, reflection, closed_ms, updated_ms) VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT(local_day) DO UPDATE SET
               reflection = COALESCE(excluded.reflection, days.reflection),
               closed_ms = excluded.closed_ms,
               updated_ms = excluded.updated_ms",
            params![local_day, value, now],
        )?;
        let removed = collect_draft_ids(
            &tx,
            "SELECT id FROM drafts WHERE surface = 'reflection' AND local_day = ?1",
            params![local_day],
        )?;
        tx.execute(
            "DELETE FROM drafts WHERE surface = 'reflection' AND local_day = ?1",
            params![local_day],
        )?;
        tx.commit()?;
        drop(conn);
        self.tombstone(removed);
        self.sync_mirror(&[local_day.to_string()]);
        self.inner.day_view(local_day)
    }

    fn reopen_day(&self, local_day: &str) -> Result<DayView> {
        if !clock::is_iso_day(local_day) {
            return Err(IntendError::Message("Unknown day.".into()));
        }
        let mut conn = self.lock()?;
        let now = clock::now_ms();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE days SET closed_ms = NULL, updated_ms = ?1 WHERE local_day = ?2",
            params![now, local_day],
        )?;
        // A reopened day with no content is not kept as an empty row.
        prune_empty_day(&tx, local_day)?;
        tx.commit()?;
        drop(conn);
        self.sync_mirror(&[local_day.to_string()]);
        self.inner.day_view(local_day)
    }

    fn delete_thought(&self, id: &str) -> Result<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let local_day: Option<String> = tx
            .query_row(
                "SELECT local_day FROM thoughts WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        tx.execute("DELETE FROM thoughts WHERE id = ?1", params![id])?;
        if let Some(day) = &local_day {
            prune_empty_day(&tx, day)?;
        }
        tx.commit()?;
        drop(conn);
        if let Some(day) = local_day {
            self.sync_mirror(&[day]);
        }
        Ok(())
    }

    fn delete_day(&self, local_day: &str) -> Result<()> {
        if !clock::is_iso_day(local_day) {
            return Err(IntendError::Message("Unknown day.".into()));
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let removed = collect_draft_ids(
            &tx,
            "SELECT id FROM drafts WHERE local_day = ?1",
            params![local_day],
        )?;
        tx.execute(
            "DELETE FROM drafts WHERE local_day = ?1",
            params![local_day],
        )?;
        tx.execute("DELETE FROM days WHERE local_day = ?1", params![local_day])?;
        tx.commit()?;
        drop(conn);
        self.tombstone(removed);
        self.sync_mirror(&[local_day.to_string()]);
        Ok(())
    }

    fn record_check_in(
        &self,
        id: &str,
        local_day: &str,
        at_ms: i64,
        offset_minutes: i32,
        answer: &str,
    ) -> Result<CheckIn> {
        validate_answer(answer)?;
        if !clock::is_iso_day(local_day) {
            return Err(IntendError::Message("Unknown day.".into()));
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO days(local_day, updated_ms) VALUES (?1, ?2)
             ON CONFLICT(local_day) DO NOTHING",
            params![local_day, at_ms],
        )?;
        tx.execute(
            "INSERT INTO check_ins(id, local_day, at_ms, offset_minutes, answer, note)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
            params![id, local_day, at_ms, offset_minutes, answer],
        )?;
        tx.commit()?;
        drop(conn);
        self.sync_mirror(&[local_day.to_string()]);
        Ok(CheckIn {
            clock: clock::format_clock(local_day, at_ms, offset_minutes),
            id: id.to_string(),
            local_day: local_day.to_string(),
            at_ms,
            offset_minutes,
            answer: answer.to_string(),
            note: None,
        })
    }

    fn attach_check_in_note(&self, id: &str, note: Option<&str>) -> Result<CheckIn> {
        let value = match note {
            Some(text) => sanitize_note(text)?,
            None => None,
        };
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let existing = load_check_in(&tx, id)?
            .ok_or_else(|| IntendError::Message("Unknown check-in.".into()))?;
        if existing.answer != "drifted" {
            return Err(IntendError::Message(
                "Only a drifted check-in keeps a note.".into(),
            ));
        }
        if let Some(text) = value.as_deref() {
            tx.execute(
                "UPDATE check_ins SET note = ?1 WHERE id = ?2",
                params![text, id],
            )?;
        }
        tx.commit()?;
        drop(conn);
        self.sync_mirror(std::slice::from_ref(&existing.local_day));
        let conn = self.lock()?;
        load_check_in(&conn, id)?.ok_or_else(|| IntendError::Message("Unknown check-in.".into()))
    }
}

fn collect_draft_ids<P: Params>(conn: &Connection, sql: &str, params: P) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params, |row| row.get::<_, String>(0))?;
    let mut ids = Vec::new();
    for row in rows {
        ids.push(row?);
    }
    Ok(ids)
}

fn apply_pragmas(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "busy_timeout", 350)?;
    conn.pragma_update(None, "synchronous", "EXTRA")?;
    conn.pragma_update(None, "journal_mode", "DELETE")?;
    let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    if fk != 1 {
        return Err(IntendError::Message("Foreign keys are off.".into()));
    }
    Ok(())
}

fn migrate(conn: &mut Connection, path: &Path, existed: bool) -> Result<()> {
    let mut version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(IntendError::NewerDatabase);
    }
    if version == SCHEMA_VERSION {
        return Ok(());
    }
    if existed && path != Path::new(":memory:") {
        let backup = path.with_extension("sqlite3.bak");
        std::fs::copy(path, &backup)?;
        crate::privacy::restrict_file(&backup)?;
        // Windows needs write access for FlushFileBuffers.
        std::fs::OpenOptions::new()
            .write(true)
            .open(&backup)?
            .sync_all()?;
    }
    if version == 0 {
        let sql = schema_without_leading_pragmas(SCHEMA_V1);
        conn.execute_batch(&sql)?;
        version = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version != 1 {
            return Err(IntendError::CorruptDatabase);
        }
    }
    if version == 1 {
        conn.execute_batch(SCHEMA_V2)?;
        version = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version != 2 {
            return Err(IntendError::CorruptDatabase);
        }
    }
    Ok(())
}

fn schema_without_leading_pragmas(sql: &str) -> String {
    sql.lines()
        .filter(|line| {
            let trimmed = line.trim();
            !(trimmed.starts_with("PRAGMA foreign_keys")
                || trimmed.starts_with("PRAGMA busy_timeout")
                || trimmed.starts_with("PRAGMA synchronous")
                || trimmed.starts_with("PRAGMA journal_mode")
                || trimmed.starts_with("--"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn integrity_ok(conn: &Connection) -> Result<()> {
    let result: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if result != "ok" {
        return Err(IntendError::CorruptDatabase);
    }
    Ok(())
}

fn validate_surface(surface: &str) -> Result<()> {
    match surface {
        "capture" | "intention" | "reflection" => Ok(()),
        _ => Err(IntendError::Message("Unknown editor.".into())),
    }
}

fn validate_answer(answer: &str) -> Result<()> {
    match answer {
        "held" | "drifted" | "later" => Ok(()),
        _ => Err(IntendError::Message("Unknown check-in answer.".into())),
    }
}

fn sanitize_note(text: &str) -> Result<Option<String>> {
    let replaced: String = text
        .chars()
        .map(|ch| match ch {
            '\u{2028}' | '\u{2029}' => ' ',
            c if c.is_control() && c != '\n' && c != '\r' => ' ',
            other => other,
        })
        .collect();
    let trimmed = replaced.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(IntendError::Message("Keep the note to one line.".into()));
    }
    let capped: String = trimmed.chars().take(200).collect();
    Ok(Some(capped))
}

fn load_day(conn: &Connection, local_day: &str) -> Result<Option<DayRecord>> {
    conn.query_row(
        "SELECT local_day, intention, reflection, closed_ms, updated_ms FROM days WHERE local_day = ?1",
        params![local_day],
        |row| {
            Ok(DayRecord {
                local_day: row.get(0)?,
                intention: row.get(1)?,
                reflection: row.get(2)?,
                closed_ms: row.get(3)?,
                updated_ms: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

fn load_thoughts(conn: &Connection, local_day: &str) -> Result<Vec<Thought>> {
    let mut stmt = conn.prepare(
        "SELECT id, local_day, captured_ms, offset_minutes, body
         FROM thoughts WHERE local_day = ?1 ORDER BY captured_ms, id",
    )?;
    let rows = stmt.query_map(params![local_day], |row| {
        let captured_ms: i64 = row.get(2)?;
        let offset_minutes: i32 = row.get(3)?;
        Ok(Thought {
            id: row.get(0)?,
            local_day: row.get(1)?,
            captured_ms,
            offset_minutes,
            body: row.get(4)?,
            clock: clock::format_clock(local_day, captured_ms, offset_minutes),
        })
    })?;
    let mut thoughts = Vec::new();
    for row in rows {
        thoughts.push(row?);
    }
    Ok(thoughts)
}

fn load_check_ins(conn: &Connection, local_day: &str) -> Result<Vec<CheckIn>> {
    let mut stmt = conn.prepare(
        "SELECT id, local_day, at_ms, offset_minutes, answer, note
         FROM check_ins WHERE local_day = ?1 ORDER BY at_ms, id",
    )?;
    let rows = stmt.query_map(params![local_day], |row| {
        let at_ms: i64 = row.get(2)?;
        let offset_minutes: i32 = row.get(3)?;
        Ok(CheckIn {
            id: row.get(0)?,
            local_day: row.get(1)?,
            at_ms,
            offset_minutes,
            answer: row.get(4)?,
            note: row.get(5)?,
            clock: clock::format_clock(local_day, at_ms, offset_minutes),
        })
    })?;
    let mut check_ins = Vec::new();
    for row in rows {
        check_ins.push(row?);
    }
    Ok(check_ins)
}

fn load_check_in(conn: &Connection, id: &str) -> Result<Option<CheckIn>> {
    conn.query_row(
        "SELECT id, local_day, at_ms, offset_minutes, answer, note FROM check_ins WHERE id = ?1",
        params![id],
        |row| {
            let local_day: String = row.get(1)?;
            let at_ms: i64 = row.get(2)?;
            let offset_minutes: i32 = row.get(3)?;
            Ok(CheckIn {
                clock: clock::format_clock(&local_day, at_ms, offset_minutes),
                id: row.get(0)?,
                local_day,
                at_ms,
                offset_minutes,
                answer: row.get(4)?,
                note: row.get(5)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

fn load_draft(conn: &Connection, surface: &str) -> Result<Option<Draft>> {
    conn.query_row(
        "SELECT surface, local_day, id, started_ms, offset_minutes, body, updated_ms
         FROM drafts WHERE surface = ?1",
        params![surface],
        |row| {
            Ok(Draft {
                surface: row.get(0)?,
                local_day: row.get(1)?,
                id: row.get(2)?,
                started_ms: row.get(3)?,
                offset_minutes: row.get(4)?,
                body: row.get(5)?,
                updated_ms: row.get(6)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

fn prune_empty_day(conn: &Connection, local_day: &str) -> Result<()> {
    let thoughts: i64 = conn.query_row(
        "SELECT count(*) FROM thoughts WHERE local_day = ?1",
        params![local_day],
        |row| row.get(0),
    )?;
    if thoughts > 0 {
        return Ok(());
    }
    let check_ins: i64 = conn.query_row(
        "SELECT count(*) FROM check_ins WHERE local_day = ?1",
        params![local_day],
        |row| row.get(0),
    )?;
    if check_ins > 0 {
        return Ok(());
    }
    let Some(record) = load_day(conn, local_day)? else {
        return Ok(());
    };
    if record.intention.is_none() && record.reflection.is_none() && record.closed_ms.is_none() {
        conn.execute("DELETE FROM days WHERE local_day = ?1", params![local_day])?;
    }
    Ok(())
}

fn adjacent_day(local_day: &str, previous: bool) -> Option<String> {
    let date = chrono::NaiveDate::parse_from_str(local_day, "%Y-%m-%d").ok()?;
    let adjacent = if previous {
        date.pred_opt()?
    } else {
        date.succ_opt()?
    };
    Some(adjacent.format("%Y-%m-%d").to_string())
}

fn load_marked_days(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT d.local_day FROM days d
         WHERE d.intention IS NOT NULL
            OR d.reflection IS NOT NULL
            OR EXISTS (SELECT 1 FROM thoughts t WHERE t.local_day = d.local_day)
            OR EXISTS (SELECT 1 FROM check_ins c WHERE c.local_day = d.local_day)
         ORDER BY d.local_day",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    let mut days = Vec::new();
    for row in rows {
        days.push(row?);
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scalar(store: &Store, sql: &str) -> i64 {
        let conn = store.lock().unwrap();
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    fn sqlite_master(conn: &Connection) -> Vec<(String, String, String)> {
        let mut stmt = conn
            .prepare(
                "SELECT type, name, COALESCE(sql, '') FROM sqlite_master
                 WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
            )
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(|row| row.unwrap())
            .collect()
    }

    #[test]
    fn schema_v1_invariants_from_check_schema() {
        let store = Store::open_in_memory().unwrap();
        {
            let conn = store.lock().unwrap();
            let fk: i64 = conn
                .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
                .unwrap();
            let version: i64 = conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap();
            assert_eq!(fk, 1);
            assert_eq!(version, 2);
        }
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 0);

        let day = "2026-12-28";
        let ms = 1798468510000i64;
        let note = "Look up. 🌿\nہیلو";
        {
            let conn = store.lock().unwrap();
            conn.execute(
                "INSERT INTO drafts VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params!["capture", day, "abc", ms, 480, note, ms],
            )
            .unwrap();
        }
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 0);

        let submit = |store: &Store| {
            let mut conn = store.lock().unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute(
                "INSERT INTO days(local_day,updated_ms) VALUES(?1,?2) ON CONFLICT(local_day) DO UPDATE SET updated_ms=excluded.updated_ms",
                params![day, ms],
            )
            .unwrap();
            tx.execute(
                "INSERT INTO thoughts VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO NOTHING",
                params!["abc", day, ms, 480, note],
            )
            .unwrap();
            let stored: (String, String) = tx
                .query_row(
                    "SELECT local_day,body FROM thoughts WHERE id=?1",
                    params!["abc"],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(stored, (day.to_string(), note.to_string()));
            tx.execute(
                "DELETE FROM drafts WHERE surface=?1 AND id=?2",
                params!["capture", "abc"],
            )
            .unwrap();
            tx.commit().unwrap();
        };

        {
            let mut conn = store.lock().unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute("DELETE FROM drafts", []).unwrap();
            let err = tx.execute(
                "INSERT INTO thoughts VALUES(?1,?2,?3,?4,?5)",
                params!["err", day, ms, 480, note],
            );
            assert!(err.is_err());
        }
        assert_eq!(scalar(&store, "SELECT count(*) FROM drafts"), 1);

        submit(&store);
        submit(&store);
        assert_eq!(scalar(&store, "SELECT count(*) FROM thoughts"), 1);
        assert_eq!(scalar(&store, "SELECT count(*) FROM drafts"), 0);

        for blank in ["", "   "] {
            let conn = store.lock().unwrap();
            let err = conn.execute(
                "INSERT INTO thoughts VALUES(?1,?2,?3,?4,?5)",
                params!["empty", day, ms, 0, blank],
            );
            assert!(err.is_err(), "blank note accepted");
        }

        {
            let conn = store.lock().unwrap();
            conn.execute(
                "UPDATE days SET intention=?1, closed_ms=?2 WHERE local_day=?3",
                params!["Look up.", ms, day],
            )
            .unwrap();
            let reflection: Option<String> = conn
                .query_row("SELECT reflection FROM days", [], |row| row.get(0))
                .unwrap();
            assert!(reflection.is_none());
            conn.execute("UPDATE days SET closed_ms=NULL", []).unwrap();
            conn.execute(
                "INSERT INTO drafts VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params!["capture", day, "other", ms, 480, note, ms],
            )
            .unwrap();
            conn.execute("DELETE FROM drafts WHERE local_day=?1", params![day])
                .unwrap();
            conn.execute("DELETE FROM days WHERE local_day=?1", params![day])
                .unwrap();
        }
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 0);
        assert_eq!(scalar(&store, "SELECT count(*) FROM thoughts"), 0);
        assert_eq!(scalar(&store, "SELECT count(*) FROM drafts"), 0);
        {
            let conn = store.lock().unwrap();
            let integrity: String = conn
                .query_row("PRAGMA integrity_check", [], |row| row.get(0))
                .unwrap();
            assert_eq!(integrity, "ok");
        }
    }

    #[test]
    fn commit_is_idempotent_and_clears_matching_draft() {
        let store = Store::open_in_memory().unwrap();
        let draft = store
            .save_draft("capture", None, "A kept thought", None)
            .unwrap()
            .unwrap();
        store
            .commit_thought(&draft.id, "A kept thought", None)
            .unwrap();
        store
            .commit_thought(&draft.id, "A kept thought", None)
            .unwrap();
        let view = store.day_view(&clock::today()).unwrap();
        assert_eq!(view.thoughts.len(), 1);
        assert!(view.capture_draft.is_none());
    }

    #[test]
    fn empty_thought_is_rejected() {
        let store = Store::open_in_memory().unwrap();
        let err = store.commit_thought("x", "   ", None).unwrap_err();
        assert!(err.to_string().contains("text"));
    }

    #[test]
    fn intention_rejects_newlines_and_blank() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.set_intention(&clock::today(), "  ").is_err());
        assert!(store
            .set_intention(&clock::today(), "Look up.\nNow.")
            .is_err());
        store
            .set_intention(&clock::today(), "Look up before the next tab.")
            .unwrap();
        let view = store.day_view(&clock::today()).unwrap();
        assert_eq!(
            view.intention.as_deref(),
            Some("Look up before the next tab.")
        );
    }

    #[test]
    fn close_and_reopen_keep_thoughts() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        store
            .set_intention(&today, "Look up before the next tab.")
            .unwrap();
        store.save_draft("capture", None, "A pause", None).unwrap();
        let draft = store.day_view(&today).unwrap().capture_draft.unwrap();
        store.commit_thought(&draft.id, "A pause", None).unwrap();
        store
            .close_day(&today, Some("The walk stayed with me."))
            .unwrap();
        let closed = store.day_view(&today).unwrap();
        assert!(closed.closed);
        assert_eq!(
            closed.reflection.as_deref(),
            Some("The walk stayed with me.")
        );
        store.reopen_day(&today).unwrap();
        let open = store.day_view(&today).unwrap();
        assert!(!open.closed);
        assert_eq!(open.thoughts.len(), 1);
    }

    #[test]
    fn newer_database_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("intend.sqlite3");
        {
            let store = Store::open(&path).unwrap();
            let conn = store.lock().unwrap();
            conn.pragma_update(None, "user_version", 3).unwrap();
        }
        let err = Store::open(&path).err().unwrap();
        assert!(matches!(err, IntendError::NewerDatabase));
    }

    #[test]
    fn adjacent_days_step_one_calendar_day_either_way() {
        let store = Store::open_in_memory().unwrap();
        store.set_intention("2026-12-26", "One").unwrap();
        store.set_intention("2026-12-28", "Two").unwrap();
        let empty = store.day_view("2026-12-27").unwrap();
        assert_eq!(empty.previous_day.as_deref(), Some("2026-12-26"));
        assert_eq!(empty.next_day.as_deref(), Some("2026-12-28"));
        let today = store.day_view(&clock::today()).unwrap();
        assert!(today.previous_day.is_some());
        assert!(today.next_day.is_some());
        let edge = store.day_view("2026-12-31").unwrap();
        assert_eq!(edge.previous_day.as_deref(), Some("2026-12-30"));
        assert_eq!(edge.next_day.as_deref(), Some("2027-01-01"));
    }

    #[test]
    fn capture_draft_day_comes_from_clock_on_first_input() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        let draft = store
            .save_draft("capture", Some("1999-01-01"), "A kept thought", None)
            .unwrap()
            .unwrap();
        assert_eq!(draft.local_day, today);
        let updated = store
            .save_draft("capture", None, "A kept thought, edited", Some(&draft.id))
            .unwrap()
            .unwrap();
        assert_eq!(updated.local_day, today);
        assert_eq!(updated.id, draft.id);
    }

    #[test]
    fn intention_draft_keeps_the_displayed_day() {
        let store = Store::open_in_memory().unwrap();
        let draft = store
            .save_draft("intention", Some("2026-12-27"), "Look up.", None)
            .unwrap()
            .unwrap();
        assert_eq!(draft.local_day, "2026-12-27");
    }

    #[test]
    fn drafts_accept_past_and_future_days() {
        let store = Store::open_in_memory().unwrap();
        let past = store
            .save_draft("intention", Some("2026-12-01"), "Past line", None)
            .unwrap()
            .unwrap();
        assert_eq!(past.local_day, "2026-12-01");
        let past_view = store.day_view("2026-12-01").unwrap();
        assert_eq!(
            past_view.intention_draft.as_ref().map(|d| d.body.as_str()),
            Some("Past line")
        );
        store.discard_draft("intention", Some(&past.id)).unwrap();

        let early_reflection = store
            .save_draft("reflection", Some("2026-12-01"), "Past reflection", None)
            .unwrap()
            .unwrap();
        assert_eq!(early_reflection.local_day, "2026-12-01");
        store
            .discard_draft("reflection", Some(&early_reflection.id))
            .unwrap();

        let future = store
            .save_draft("intention", Some("2027-01-15"), "Future line", None)
            .unwrap()
            .unwrap();
        assert_eq!(future.local_day, "2027-01-15");
        store
            .save_draft("reflection", Some("2027-01-15"), "Future reflection", None)
            .unwrap();
        let future_view = store.day_view("2027-01-15").unwrap();
        assert_eq!(
            future_view
                .intention_draft
                .as_ref()
                .map(|d| d.local_day.as_str()),
            Some("2027-01-15")
        );
        assert_eq!(
            future_view
                .reflection_draft
                .as_ref()
                .map(|d| d.body.as_str()),
            Some("Future reflection")
        );
    }

    #[test]
    fn intention_draft_on_another_day_is_kept_not_overwritten() {
        let store = Store::open_in_memory().unwrap();
        let kept = store
            .save_draft(
                "intention",
                Some("2026-12-27"),
                "Today's unsent draft",
                None,
            )
            .unwrap()
            .unwrap();
        let skipped = store
            .save_draft("intention", Some("2026-12-28"), "Tomorrow's words", None)
            .unwrap();
        assert!(skipped.is_none());
        assert_eq!(scalar(&store, "SELECT count(*) FROM drafts"), 1);
        let still = store
            .day_view("2026-12-27")
            .unwrap()
            .intention_draft
            .unwrap();
        assert_eq!(still.id, kept.id);
        assert_eq!(still.local_day, "2026-12-27");
        assert_eq!(still.body, "Today's unsent draft");

        let same_day = store
            .save_draft(
                "intention",
                Some("2026-12-27"),
                "Today's draft, edited",
                Some(&kept.id),
            )
            .unwrap()
            .unwrap();
        assert_eq!(same_day.id, kept.id);
        assert_eq!(same_day.body, "Today's draft, edited");
    }

    #[test]
    fn stale_reflection_draft_is_kept_when_the_day_differs() {
        let store = Store::open_in_memory().unwrap();
        let kept = store
            .save_draft("reflection", Some("2026-12-27"), "Old reflection", None)
            .unwrap()
            .unwrap();
        let skipped = store
            .save_draft("reflection", Some("2026-12-28"), "New reflection", None)
            .unwrap();
        assert!(skipped.is_none());
        let still = store
            .day_view("2026-12-27")
            .unwrap()
            .reflection_draft
            .unwrap();
        assert_eq!(still.id, kept.id);
        assert_eq!(still.body, "Old reflection");
    }

    #[test]
    fn capture_draft_keeps_its_start_day_when_the_day_differs() {
        let store = Store::open_in_memory().unwrap();
        let draft = store
            .save_draft("capture", None, "Late thought", None)
            .unwrap()
            .unwrap();
        let day = draft.local_day.clone();
        let edited = store
            .save_draft(
                "capture",
                Some("1999-01-01"),
                "Late thought, edited",
                Some(&draft.id),
            )
            .unwrap()
            .unwrap();
        assert_eq!(edited.id, draft.id);
        assert_eq!(edited.local_day, day);
        assert_eq!(edited.body, "Late thought, edited");
    }

    #[test]
    fn intention_and_thoughts_accept_past_and_future_days() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        store.set_intention("2001-01-02", "A past line").unwrap();
        store.set_intention("2099-12-30", "A future line").unwrap();
        let past = store
            .commit_thought("past-id", "A past thought", Some("2001-01-02"))
            .unwrap();
        assert_eq!(past.local_day, "2001-01-02");
        assert!(past.clock.is_empty());
        let future = store
            .commit_thought("future-id", "A future thought", Some("2099-12-30"))
            .unwrap();
        assert_eq!(future.local_day, "2099-12-30");
        assert!(future.clock.is_empty());

        let past_view = store.day_view("2001-01-02").unwrap();
        assert_eq!(past_view.intention.as_deref(), Some("A past line"));
        assert_eq!(past_view.thoughts.len(), 1);
        let future_view = store.day_view("2099-12-30").unwrap();
        assert_eq!(future_view.intention.as_deref(), Some("A future line"));
        assert_eq!(future_view.thoughts.len(), 1);
        let today_view = store.day_view(&today).unwrap();
        assert!(today_view.intention.is_none());
        assert!(today_view.thoughts.is_empty());

        let snapshot = store.snapshot(None).unwrap();
        assert!(snapshot.strip_intention.is_none());
        assert_eq!(
            snapshot.marked_days,
            vec!["2001-01-02".to_string(), "2099-12-30".to_string()]
        );
        assert!(store
            .commit_thought("bad-id", "Bad day", Some("not-a-day"))
            .is_err());
    }

    #[test]
    fn inline_thought_uses_its_explicit_day_and_leaves_the_capture_draft() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        let draft = store
            .save_draft("capture", None, "Still being typed", None)
            .unwrap()
            .unwrap();
        let past = store
            .commit_thought("inline-past", "A past thought", Some("2001-01-02"))
            .unwrap();
        assert_eq!(past.local_day, "2001-01-02");
        assert!(past.clock.is_empty());
        let kept = store.day_view(&today).unwrap().capture_draft.unwrap();
        assert_eq!(kept.id, draft.id);
        assert_eq!(kept.body, "Still being typed");

        let view = store.day_view("2001-01-02").unwrap();
        assert_eq!(view.thoughts.len(), 1);
        assert!(view.thoughts[0].clock.is_empty());

        let capture = store
            .commit_thought(&draft.id, "Still being typed", None)
            .unwrap();
        assert_eq!(capture.local_day, today);
        assert_eq!(capture.clock.len(), 5);
        assert!(store.day_view(&today).unwrap().capture_draft.is_none());
    }

    #[test]
    fn commit_without_a_day_uses_the_rust_clock() {
        let store = Store::open_in_memory().unwrap();
        let thought = store
            .commit_thought("no-draft-id", "A capture thought", None)
            .unwrap();
        assert_eq!(thought.local_day, clock::today());
        assert_eq!(thought.clock.len(), 5);
    }

    #[test]
    fn set_intention_and_save_draft_keep_another_days_intention_draft() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        let kept = store
            .save_draft("intention", Some(&today), "Today's unsent words", None)
            .unwrap()
            .unwrap();

        store
            .set_intention("2099-12-30", "Tomorrow's saved line")
            .unwrap();
        let still = store.day_view(&today).unwrap().intention_draft.unwrap();
        assert_eq!(still.id, kept.id);
        assert_eq!(still.body, "Today's unsent words");

        let skipped = store
            .save_draft("intention", Some("2099-12-30"), "Tomorrow's typing", None)
            .unwrap();
        assert!(skipped.is_none());
        assert!(store
            .save_draft("intention", Some("2099-12-30"), "", None)
            .unwrap()
            .is_none());
        let still = store.day_view(&today).unwrap().intention_draft.unwrap();
        assert_eq!(still.body, "Today's unsent words");

        store.set_intention(&today, "Today's saved line").unwrap();
        assert!(store.day_view(&today).unwrap().intention_draft.is_none());
    }

    #[test]
    fn day_label_includes_the_year_outside_the_current_year() {
        let store = Store::open_in_memory().unwrap();
        let same = store.snapshot_for(None, "2026-12-29").unwrap();
        assert_eq!(same.day.label, "Tuesday, 29 December");
        let other = store
            .snapshot_for(Some("2025-12-29"), "2026-12-29")
            .unwrap();
        assert_eq!(other.day.label, "Monday, 29 December 2025");
    }

    #[test]
    fn future_intention_becomes_todays_on_rollover() {
        let store = Store::open_in_memory().unwrap();
        store
            .set_intention("2026-12-30", "Look up before the next tab.")
            .unwrap();
        let before = store.snapshot_for(None, "2026-12-29").unwrap();
        assert_eq!(before.today, "2026-12-29");
        assert_eq!(before.day.local_day, "2026-12-29");
        assert!(before.day.intention.is_none());
        assert!(before.strip_intention.is_none());

        let after = store.snapshot_for(None, "2026-12-30").unwrap();
        assert_eq!(after.today, "2026-12-30");
        assert_eq!(after.day.local_day, "2026-12-30");
        assert_eq!(
            after.day.intention.as_deref(),
            Some("Look up before the next tab.")
        );
        assert_eq!(
            after.strip_intention.as_deref(),
            Some("Look up before the next tab.")
        );
        assert!(!after.day_closed);
    }

    #[test]
    fn empty_reflection_does_not_create_a_day() {
        let store = Store::open_in_memory().unwrap();
        store.set_reflection("2026-12-28", Some("   ")).unwrap();
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 0);
        store.set_intention("2026-12-28", "Look up.").unwrap();
        store
            .set_reflection("2026-12-28", Some("The walk stayed."))
            .unwrap();
        store.set_reflection("2026-12-28", Some("")).unwrap();
        let view = store.day_view("2026-12-28").unwrap();
        assert!(view.reflection.is_none());
        assert_eq!(view.intention.as_deref(), Some("Look up."));
    }

    #[test]
    fn deleting_the_last_thought_removes_an_empty_day() {
        let store = Store::open_in_memory().unwrap();
        let draft = store
            .save_draft("capture", None, "Only thought", None)
            .unwrap()
            .unwrap();
        let thought = store
            .commit_thought(&draft.id, "Only thought", None)
            .unwrap();
        store.delete_thought(&thought.id).unwrap();
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 0);
        assert_eq!(scalar(&store, "SELECT count(*) FROM thoughts"), 0);
    }

    #[test]
    fn deleting_last_thought_keeps_a_day_with_an_intention() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        store.set_intention(&today, "Look up.").unwrap();
        let draft = store
            .save_draft("capture", None, "A pause", None)
            .unwrap()
            .unwrap();
        let thought = store.commit_thought(&draft.id, "A pause", None).unwrap();
        store.delete_thought(&thought.id).unwrap();
        let view = store.day_view(&today).unwrap();
        assert_eq!(view.intention.as_deref(), Some("Look up."));
        assert!(view.thoughts.is_empty());
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 1);
    }

    #[test]
    fn deleting_last_thought_keeps_a_closed_day() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        let draft = store
            .save_draft("capture", None, "A pause", None)
            .unwrap()
            .unwrap();
        let thought = store.commit_thought(&draft.id, "A pause", None).unwrap();
        store.close_day(&today, None).unwrap();
        store.delete_thought(&thought.id).unwrap();
        let view = store.day_view(&today).unwrap();
        assert!(view.closed);
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 1);
    }

    #[test]
    fn reopening_an_empty_closed_day_removes_its_row() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        let draft = store
            .save_draft("capture", None, "A pause", None)
            .unwrap()
            .unwrap();
        let thought = store.commit_thought(&draft.id, "A pause", None).unwrap();
        store.close_day(&today, None).unwrap();
        store.delete_thought(&thought.id).unwrap();
        let view = store.reopen_day(&today).unwrap();
        assert!(!view.closed);
        assert_eq!(scalar(&store, "SELECT count(*) FROM days"), 0);
    }

    #[cfg(unix)]
    #[test]
    fn migration_backup_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("intend.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE legacy(x TEXT); INSERT INTO legacy VALUES ('a');")
                .unwrap();
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let _store = Store::open(&path).unwrap();
        let backup = path.with_extension("sqlite3.bak");
        assert!(backup.exists());
        let mode = std::fs::metadata(&backup).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn opened_database_files_are_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("intend.sqlite3");
        let _store = Store::open(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777;
            let db_mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(db_mode, 0o600);
        }
    }

    fn enqueue_test_job<T, F>(
        store: &Store,
        arrival: &Mutex<Vec<String>>,
        tag: &str,
        job: F,
    ) -> std::sync::mpsc::Receiver<Result<T>>
    where
        T: Send + 'static,
        F: FnOnce(&WriterState) -> Result<T> + Send + 'static,
    {
        let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
        let mut order = arrival.lock().unwrap();
        order.push(tag.to_string());
        store
            .writer
            .send(Box::new(move |state| {
                let _ = reply_tx.send(job(state));
            }))
            .unwrap();
        drop(order);
        reply_rx
    }

    #[test]
    fn writer_queue_runs_saves_in_arrival_order_and_never_resurrects_commit() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        store
            .writer
            .send(Box::new(move |_| {
                let _ = started_tx.send(());
                std::thread::sleep(Duration::from_millis(150));
            }))
            .unwrap();
        started_rx.recv().unwrap();

        let arrival = Arc::new(Mutex::new(Vec::<String>::new()));
        let executed = Arc::new(Mutex::new(Vec::<String>::new()));
        let mut workers = Vec::new();
        for worker in 0..4 {
            let store = Arc::clone(&store);
            let arrival = Arc::clone(&arrival);
            let executed = Arc::clone(&executed);
            workers.push(std::thread::spawn(move || {
                let mut local = Vec::new();
                for step in 0..5 {
                    let tag = format!("w{worker}-s{step}");
                    let body = format!("body {tag}");
                    let tag_for_job = tag.clone();
                    let exec = Arc::clone(&executed);
                    let rx = enqueue_test_job(&store, &arrival, &tag, move |state| {
                        let result = state.save_draft("capture", None, &body, Some("draft-1"));
                        exec.lock().unwrap().push(tag_for_job);
                        result
                    });
                    local.push((tag, rx));
                }
                local
            }));
        }
        let mut all = Vec::new();
        for worker in workers {
            all.extend(worker.join().unwrap());
        }
        let mut remaining = Vec::new();
        for (tag, rx) in all {
            let reply = rx.recv().unwrap();
            remaining.push((tag, reply));
        }
        for (tag, reply) in &remaining {
            let draft = reply.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(draft.id, "draft-1");
            assert_eq!(draft.body, format!("body {tag}"));
        }
        let arrival_order = arrival.lock().unwrap().clone();
        let exec_order = executed.lock().unwrap().clone();
        assert_eq!(arrival_order.len(), 20);
        assert_eq!(exec_order, arrival_order);
        let last_body = format!("body {}", arrival_order.last().unwrap());
        let view = store.day_view(&clock::today()).unwrap();
        assert_eq!(view.capture_draft.unwrap().body, last_body);

        let commit = store.commit_thought("draft-1", "Committed", None).unwrap();
        assert_eq!(commit.id, "draft-1");
        let late = store
            .save_draft("capture", None, "late words", Some("draft-1"))
            .unwrap();
        assert!(late.is_none());
        let view = store.day_view(&clock::today()).unwrap();
        assert!(view.capture_draft.is_none());
        assert_eq!(view.thoughts, vec![commit]);
    }

    #[test]
    fn concurrent_saves_and_commit_never_resurrect_a_draft() {
        for _ in 0..10 {
            let store = Arc::new(Store::open_in_memory().unwrap());
            let draft = store
                .save_draft("capture", None, "Start", None)
                .unwrap()
                .unwrap();
            let id = draft.id;
            let barrier = Arc::new(std::sync::Barrier::new(5));
            let mut handles = Vec::new();
            for worker in 0..4 {
                let store = Arc::clone(&store);
                let barrier = Arc::clone(&barrier);
                let id = id.clone();
                handles.push(std::thread::spawn(move || {
                    barrier.wait();
                    let body = format!("save {worker}");
                    if let Some(saved) =
                        store.save_draft("capture", None, &body, Some(&id)).unwrap()
                    {
                        assert_eq!(saved.id, id);
                    }
                }));
            }
            let committer = Arc::clone(&store);
            let commit_barrier = Arc::clone(&barrier);
            let commit_id = id.clone();
            handles.push(std::thread::spawn(move || {
                commit_barrier.wait();
                committer
                    .commit_thought(&commit_id, "Committed", None)
                    .unwrap();
            }));
            for handle in handles {
                handle.join().unwrap();
            }
            let view = store.day_view(&clock::today()).unwrap();
            assert!(view.capture_draft.is_none());
            assert_eq!(view.thoughts.len(), 1);
            assert_eq!(view.thoughts[0].body, "Committed");
        }
    }

    #[test]
    fn inline_commit_tombstones_its_id_for_late_drafts() {
        let store = Store::open_in_memory().unwrap();
        store
            .commit_thought("inline-id", "Added on an earlier day", Some("2001-01-02"))
            .unwrap();
        assert!(store
            .save_draft("capture", None, "Late capture", Some("inline-id"))
            .unwrap()
            .is_none());
        assert_eq!(scalar(&store, "SELECT count(*) FROM drafts"), 0);
    }

    #[test]
    fn pending_job_labels_cover_queued_and_running_jobs() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        store
            .writer
            .send(Box::new(move |_| {
                let _ = started_tx.send(());
                let _ = release_rx.recv();
            }))
            .unwrap();
        started_rx.recv().unwrap();

        let saver = Arc::clone(&store);
        let handle = std::thread::spawn(move || {
            saver
                .save_draft("capture", None, "Pending words", None)
                .unwrap()
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !store
            .inner
            .pending_labels()
            .iter()
            .any(|label| label == "save_draft(capture)")
        {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!store.drain_writes(Duration::from_millis(20)));
        release_tx.send(()).unwrap();
        handle.join().unwrap();
        assert!(store.inner.pending_labels().is_empty());
        assert!(store.drain_writes(Duration::from_secs(2)));
    }

    #[test]
    fn discarded_draft_id_is_not_resurrected_by_a_late_save() {
        let store = Store::open_in_memory().unwrap();
        let draft = store
            .save_draft("capture", None, "Words to discard", None)
            .unwrap()
            .unwrap();
        store.discard_draft("capture", Some(&draft.id)).unwrap();
        assert!(store
            .save_draft("capture", None, "Late words", Some(&draft.id))
            .unwrap()
            .is_none());
        assert!(store
            .day_view(&clock::today())
            .unwrap()
            .capture_draft
            .is_none());

        let another = store
            .save_draft("capture", None, "Discard all", None)
            .unwrap()
            .unwrap();
        store.discard_draft("capture", None).unwrap();
        assert!(store
            .save_draft("capture", None, "Late again", Some(&another.id))
            .unwrap()
            .is_none());
        assert!(store
            .day_view(&clock::today())
            .unwrap()
            .capture_draft
            .is_none());
    }

    #[test]
    fn check_in_answers_and_notes_round_trip() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        store.set_intention(&today, "Look up.").unwrap();
        let before: i64 = {
            let conn = store.lock().unwrap();
            conn.query_row(
                "SELECT updated_ms FROM days WHERE local_day = ?1",
                params![today],
                |row| row.get(0),
            )
            .unwrap()
        };
        let held = store
            .record_check_in("held-1", &today, 1_700_000_000_000, 0, "held")
            .unwrap();
        assert_eq!(held.answer, "held");
        assert_eq!(held.id, "held-1");
        assert_eq!(held.at_ms, 1_700_000_000_000);
        assert!(held.note.is_none());
        assert_eq!(held.local_day, today);
        let after: i64 = {
            let conn = store.lock().unwrap();
            conn.query_row(
                "SELECT updated_ms FROM days WHERE local_day = ?1",
                params![today],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert_eq!(before, after);
        let drifted = store
            .record_check_in("drift-1", &today, 1_700_000_000_100, 0, "drifted")
            .unwrap();
        let noted = store
            .attach_check_in_note(&drifted.id, Some("  A message  "))
            .unwrap();
        assert_eq!(noted.note.as_deref(), Some("A message"));
        let skipped = store.attach_check_in_note(&drifted.id, None).unwrap();
        assert_eq!(skipped.note.as_deref(), Some("A message"));
        assert!(store
            .record_check_in("bad-1", &today, 1, 0, "maybe")
            .is_err());
        assert!(store.attach_check_in_note(&held.id, Some("Nope")).is_err());
        assert!(store
            .attach_check_in_note(&drifted.id, Some("one\ntwo"))
            .is_err());
        let later = store
            .record_check_in("later-1", &today, 1_700_000_000_200, 0, "later")
            .unwrap();
        assert_eq!(later.answer, "later");
        let rows = store.check_ins_for(&today).unwrap();
        assert_eq!(rows.len(), 3);
        store.delete_day(&today).unwrap();
        assert_eq!(scalar(&store, "SELECT count(*) FROM check_ins"), 0);
    }

    #[test]
    fn check_in_notes_replace_separators_and_cap_length() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        store.set_intention(&today, "Look up.").unwrap();
        let drifted = store
            .record_check_in("note-1", &today, 1, 0, "drifted")
            .unwrap();
        let noted = store
            .attach_check_in_note(&drifted.id, Some("one\u{2028}two\u{2029}three\u{0085}four"))
            .unwrap();
        assert_eq!(noted.note.as_deref(), Some("one two three four"));
        let long = "a".repeat(240);
        let capped = store
            .attach_check_in_note(&drifted.id, Some(&long))
            .unwrap();
        assert_eq!(capped.note.as_ref().map(|n| n.chars().count()), Some(200));
    }

    #[test]
    fn blank_check_in_notes_are_rejected_by_schema() {
        let store = Store::open_in_memory().unwrap();
        let today = clock::today();
        store.set_intention(&today, "Look up.").unwrap();
        let drifted = store
            .record_check_in("blank-1", &today, 1, 0, "drifted")
            .unwrap();
        let conn = store.lock().unwrap();
        let err = conn.execute(
            "UPDATE check_ins SET note = ?1 WHERE id = ?2",
            params!["   ", drifted.id],
        );
        assert!(err.is_err());
    }

    #[test]
    fn v1_then_v2_matches_current_schema_master() {
        let stepped = Connection::open_in_memory().unwrap();
        apply_pragmas(&stepped).unwrap();
        stepped
            .execute_batch(&schema_without_leading_pragmas(SCHEMA_V1))
            .unwrap();
        stepped.execute_batch(SCHEMA_V2).unwrap();
        let current = Connection::open_in_memory().unwrap();
        apply_pragmas(&current).unwrap();
        current
            .execute_batch(include_str!("../../docs/schema.sql"))
            .unwrap();
        assert_eq!(sqlite_master(&stepped), sqlite_master(&current));
        let version: i64 = stepped
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 2);
    }

    #[test]
    fn v1_database_migrates_to_check_ins_with_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("intend.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            apply_pragmas(&conn).unwrap();
            conn.execute_batch(&schema_without_leading_pragmas(SCHEMA_V1))
                .unwrap();
            conn.execute(
                "INSERT INTO days(local_day, intention, updated_ms) VALUES (?1, ?2, ?3)",
                params!["2026-12-28", "Look up.", 1i64],
            )
            .unwrap();
            let version: i64 = conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap();
            assert_eq!(version, 1);
        }
        let store = Store::open(&path).unwrap();
        {
            let conn = store.lock().unwrap();
            let version: i64 = conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap();
            assert_eq!(version, 2);
            let intention: String = conn
                .query_row(
                    "SELECT intention FROM days WHERE local_day = ?1",
                    params!["2026-12-28"],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(intention, "Look up.");
            conn.execute(
                "INSERT INTO check_ins(id, local_day, at_ms, offset_minutes, answer, note)
                 VALUES ('c1', '2026-12-28', 1, 0, 'held', NULL)",
                [],
            )
            .unwrap();
        }
        let backup = path.with_extension("sqlite3.bak");
        assert!(backup.exists());
        let backup_conn = Connection::open(&backup).unwrap();
        let backup_version: i64 = backup_conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(backup_version, 1);
    }
}
