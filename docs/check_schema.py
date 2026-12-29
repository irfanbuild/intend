"""Run python3 check_schema.py alongside schema.sql. Only uses an in-memory database."""
from pathlib import Path
import sqlite3
db = sqlite3.connect(':memory:')
db.executescript(Path(__file__).with_name('schema.sql').read_text(encoding='utf-8'))
def scalar(query):
    return db.execute(query).fetchone()[0]
assert scalar('PRAGMA foreign_keys') == 1
assert scalar('PRAGMA user_version') == 1
assert scalar('SELECT count(*) FROM days') == 0
day = '2026-12-28'
ms = 1798468510000
note = 'Look up. 🌿\nہیلو'
with db:
    db.execute('INSERT INTO drafts VALUES(?,?,?,?,?,?,?)',('capture',day,'abc',ms,480,note,ms))
assert scalar('SELECT count(*) FROM days') == 0
def submit():
    with db:
        db.execute('INSERT INTO days(local_day,updated_ms) VALUES(?,?) ON CONFLICT(local_day) DO UPDATE SET updated_ms=excluded.updated_ms',(day,ms))
        db.execute('INSERT INTO thoughts VALUES(?,?,?,?,?) ON CONFLICT(id) DO NOTHING',('abc',day,ms,480,note))
        assert db.execute('SELECT local_day,body FROM thoughts WHERE id=?',('abc',)).fetchone()==(day,note)
        db.execute('DELETE FROM drafts WHERE surface=? AND id=?',('capture','abc'))
try:
    with db:
        db.execute('DELETE FROM drafts')
        db.execute('INSERT INTO thoughts VALUES(?,?,?,?,?)',('err',day,ms,480,note))
except sqlite3.IntegrityError:
    pass
else:
    raise AssertionError('Missing parent day should fail')
assert scalar('SELECT count(*) FROM drafts') == 1
submit()
submit()
assert scalar('SELECT count(*) FROM thoughts') == 1
assert scalar('SELECT count(*) FROM drafts') == 0
for blank in ('', '   '):
    try:
        with db:
            db.execute('INSERT INTO thoughts VALUES(?,?,?,?,?)',('empty',day,ms,0,blank))
    except sqlite3.IntegrityError:
        continue
    raise AssertionError('Blank note accepted')
with db:
    db.execute('UPDATE days SET intention=?, closed_ms=? WHERE local_day=?',('Look up.',ms,day))
assert scalar('SELECT reflection FROM days') is None
with db:
    db.execute('UPDATE days SET closed_ms=NULL')
    db.execute('INSERT INTO drafts VALUES(?,?,?,?,?,?,?)',('capture',day,'other',ms,480,note,ms))
    db.execute('DELETE FROM drafts WHERE local_day=?',(day,))
    db.execute('DELETE FROM days WHERE local_day=?',(day,))
assert all(scalar('SELECT count(*) FROM '+table)==0 for table in ('days','thoughts','drafts'))
assert scalar('PRAGMA integrity_check')=='ok'
print('Passed schema v1 checks on SQLite',sqlite3.sqlite_version)
