//! Read-only markdown mirror: one Logseq-friendly outline file per day.
//!
//! SQLite stays the source of truth. After each committed change the store asks
//! the mirror to rewrite that day's file. A mirror failure never reaches the
//! caller, never touches the database, and never logs journal text.

use crate::store::{CheckIn, DayRecord, Thought};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What the store hands back for one day: the day row (if any), its thoughts and check-ins.
pub type DayData = (Option<DayRecord>, Vec<Thought>, Vec<CheckIn>);

pub struct Mirror {
    dir: PathBuf,
    /// Days whose last write failed; retried on the next change. The lock is
    /// held across load, render and write so the last writer always sees the
    /// latest committed state.
    pending: Mutex<BTreeSet<String>>,
}

impl Mirror {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            pending: Mutex::new(BTreeSet::new()),
        }
    }

    /// Rewrite the files for `days` (plus any earlier failures). Never panics
    /// and never returns an error: failures are logged generically and retried.
    pub fn sync<E>(&self, days: &[String], load: impl Fn(&str) -> Result<DayData, E>) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let mut todo = pending.clone();
        todo.extend(days.iter().cloned());
        for day in todo {
            let ok = match load(&day) {
                Ok((record, thoughts, check_ins)) => {
                    self.apply(&day, record.as_ref(), &thoughts, &check_ins)
                }
                Err(_) => false,
            };
            if ok {
                pending.remove(&day);
            } else {
                pending.insert(day);
                eprintln!("intend: markdown mirror write failed");
            }
        }
    }

    fn apply(
        &self,
        day: &str,
        record: Option<&DayRecord>,
        thoughts: &[Thought],
        check_ins: &[CheckIn],
    ) -> bool {
        if !crate::clock::is_iso_day(day) {
            return false;
        }
        let path = self.dir.join(format!("{day}.md"));
        match render_day(record, thoughts, check_ins) {
            Some(text) => write_atomic(&self.dir, &path, text.as_bytes()).is_ok(),
            None => match fs::remove_file(&path) {
                Ok(()) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            },
        }
    }
}

/// The outline for one day, or `None` when the day has nothing to show.
pub fn render_day(
    record: Option<&DayRecord>,
    thoughts: &[Thought],
    check_ins: &[CheckIn],
) -> Option<String> {
    let mut out = String::new();
    if let Some(intention) = record.and_then(|r| r.intention.as_deref()) {
        push_block(&mut out, "intention:: ", intention);
    }
    for thought in thoughts {
        let prefix = if thought.clock.is_empty() {
            String::new()
        } else {
            format!("{} ", thought.clock)
        };
        push_block(&mut out, &prefix, &thought.body);
    }
    if !check_ins.is_empty() {
        out.push_str("- Check-ins\n");
        for check_in in check_ins {
            out.push('\t');
            out.push_str("- ");
            if !check_in.clock.is_empty() {
                out.push_str(&check_in.clock);
                out.push(' ');
            }
            out.push_str(&check_in.answer);
            if let Some(note) = check_in.note.as_deref() {
                out.push_str(": ");
                out.push_str(note);
            }
            out.push('\n');
        }
    }
    if let Some(reflection) = record.and_then(|r| r.reflection.as_deref()) {
        push_block(&mut out, "reflection:: ", reflection);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// One block: the first line after `prefix`, further non-blank lines as tab-indented children.
fn push_block(out: &mut String, prefix: &str, text: &str) {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized
        .split('\n')
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty());
    let Some(first) = lines.next() else {
        return;
    };
    out.push_str("- ");
    out.push_str(prefix);
    out.push_str(first.trim_start());
    out.push('\n');
    for line in lines {
        out.push_str("\t- ");
        out.push_str(line.trim_start());
        out.push('\n');
    }
}

/// Write `bytes` to `path` via a temp file in `dir`: write, fsync, rename, fsync the dir.
/// The folder is created 0700 and files 0600 (Unix).
pub fn write_atomic(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    ensure_dir(dir)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| std::io::Error::other("bad file name"))?;
    let tmp = dir.join(format!(".{name}.tmp"));
    let _ = fs::remove_file(&tmp);
    let result = (|| {
        let mut file = open_private(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        crate::privacy::replace_file(&tmp, path)?;
        sync_dir(dir)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn ensure_dir(dir: &Path) -> std::io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

fn open_private(path: &Path) -> std::io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(dir)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thought(clock: &str, body: &str) -> Thought {
        Thought {
            id: "t".into(),
            local_day: "2026-12-29".into(),
            captured_ms: 0,
            offset_minutes: 0,
            body: body.into(),
            clock: clock.into(),
        }
    }

    fn record(intention: Option<&str>, reflection: Option<&str>) -> DayRecord {
        DayRecord {
            local_day: "2026-12-29".into(),
            intention: intention.map(Into::into),
            reflection: reflection.map(Into::into),
            closed_ms: None,
            updated_ms: 0,
        }
    }

    #[test]
    fn formats_intention_thoughts_and_reflection() {
        let rec = record(Some("Look up before the next tab."), Some("Slower today."));
        let text = render_day(
            Some(&rec),
            &[
                thought("09:18", "Reached for the news while the kettle boiled."),
                thought("11:02", "Noticed it again."),
            ],
            &[],
        )
        .unwrap();
        assert_eq!(
            text,
            "- intention:: Look up before the next tab.\n\
             - 09:18 Reached for the news while the kettle boiled.\n\
             - 11:02 Noticed it again.\n\
             - reflection:: Slower today.\n"
        );
    }

    #[test]
    fn multi_line_thought_becomes_children() {
        let text = render_day(
            None,
            &[thought(
                "09:18",
                "first line\r\nsecond line\n\n  third line  \n",
            )],
            &[],
        )
        .unwrap();
        assert_eq!(
            text,
            "- 09:18 first line\n\t- second line\n\t- third line\n"
        );
    }

    #[test]
    fn a_thought_without_a_clock_omits_the_time() {
        let text = render_day(None, &[thought("", "Added to an earlier day.")], &[]).unwrap();
        assert_eq!(text, "- Added to an earlier day.\n");
    }

    #[test]
    fn multi_line_reflection_becomes_children() {
        let rec = record(None, Some("one\ntwo"));
        let text = render_day(Some(&rec), &[], &[]).unwrap();
        assert_eq!(text, "- reflection:: one\n\t- two\n");
    }

    #[test]
    fn empty_day_renders_nothing() {
        assert_eq!(render_day(None, &[], &[]), None);
        assert_eq!(render_day(Some(&record(None, None)), &[], &[]), None);
    }

    #[test]
    fn check_ins_render_as_a_short_list() {
        let rec = record(Some("Look up."), None);
        let text = render_day(
            Some(&rec),
            &[],
            &[
                CheckIn {
                    id: "c1".into(),
                    local_day: "2026-12-29".into(),
                    at_ms: 0,
                    offset_minutes: 0,
                    answer: "held".into(),
                    note: None,
                    clock: "10:30".into(),
                },
                CheckIn {
                    id: "c2".into(),
                    local_day: "2026-12-29".into(),
                    at_ms: 1,
                    offset_minutes: 0,
                    answer: "drifted".into(),
                    note: Some("A message".into()),
                    clock: "12:00".into(),
                },
            ],
        )
        .unwrap();
        assert_eq!(
            text,
            "- intention:: Look up.\n\
             - Check-ins\n\
             \t- 10:30 held\n\
             \t- 12:00 drifted: A message\n"
        );
    }

    #[test]
    fn writes_atomically_with_private_modes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Intend");
        let path = dir.join("2026-12-29.md");
        write_atomic(&dir, &path, b"- a\n").unwrap();
        write_atomic(&dir, &path, b"- b\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "- b\n");
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "no temp file left behind");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }
    }

    #[test]
    fn sync_writes_then_removes_an_empty_day() {
        let tmp = tempfile::tempdir().unwrap();
        let mirror = Mirror::new(tmp.path().join("Intend"));
        let day = "2026-12-29".to_string();
        let path = tmp.path().join("Intend").join("2026-12-29.md");
        mirror.sync(std::slice::from_ref(&day), |_| -> Result<DayData, ()> {
            Ok((None, vec![thought("09:18", "hello")], vec![]))
        });
        assert_eq!(fs::read_to_string(&path).unwrap(), "- 09:18 hello\n");
        mirror.sync(std::slice::from_ref(&day), |_| -> Result<DayData, ()> {
            Ok((Some(record(None, None)), vec![], vec![]))
        });
        assert!(!path.exists());
        // Removing a file that is already gone is fine.
        mirror.sync(std::slice::from_ref(&day), |_| -> Result<DayData, ()> {
            Ok((None, vec![], vec![]))
        });
        assert!(mirror.pending.lock().unwrap().is_empty());
    }

    #[test]
    fn failed_write_is_retried_on_the_next_change() {
        let tmp = tempfile::tempdir().unwrap();
        let blocker = tmp.path().join("Intend");
        // A file where the folder should be makes every write fail.
        fs::write(&blocker, b"x").unwrap();
        let mirror = Mirror::new(blocker.clone());
        let a = "2026-12-28".to_string();
        let b = "2026-12-29".to_string();
        let load =
            |_: &str| -> Result<DayData, ()> { Ok((None, vec![thought("09:18", "hi")], vec![])) };
        mirror.sync(std::slice::from_ref(&a), load);
        assert!(mirror.pending.lock().unwrap().contains(&a));
        fs::remove_file(&blocker).unwrap();
        mirror.sync(std::slice::from_ref(&b), load);
        assert!(mirror.pending.lock().unwrap().is_empty());
        assert!(blocker.join("2026-12-28.md").exists());
        assert!(blocker.join("2026-12-29.md").exists());
    }

    #[test]
    fn rejects_non_day_names() {
        let tmp = tempfile::tempdir().unwrap();
        let mirror = Mirror::new(tmp.path().join("Intend"));
        assert!(!mirror.apply("../evil", None, &[thought("09:18", "x")], &[]));
    }

    #[test]
    fn store_commits_mirror_and_delete_day_removes_the_file() {
        use crate::store::Store;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Intend");
        let store = Store::open_in_memory()
            .unwrap()
            .with_mirror(Mirror::new(dir.clone()));
        let today = crate::clock::today();
        let path = dir.join(format!("{today}.md"));
        store.set_intention(&today, "Look up.").unwrap();
        let t = store
            .commit_thought("a1", "line one\nline two", None)
            .unwrap();
        store.set_reflection(&today, Some("Calm.")).unwrap();
        store
            .record_check_in("held-1", &today, crate::clock::now_ms(), 0, "held")
            .unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("- intention:: Look up.\n- "));
        assert!(text.contains("\t- line two\n"));
        assert!(text.contains("- Check-ins\n"));
        assert!(text.contains(" held\n"));
        assert!(text.ends_with("- reflection:: Calm.\n"));
        store.delete_thought(&t.id).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("line one"));
        store.close_day(&today, None).unwrap();
        store.reopen_day(&today).unwrap();
        assert!(path.exists());
        store.delete_day(&today).unwrap();
        assert!(!path.exists());
    }
}
