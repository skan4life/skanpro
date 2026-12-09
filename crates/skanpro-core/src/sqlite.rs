//! Reading tables out of SQLite files, as other browsers keep their
//! passwords and history in them (D-111). Read-only, rowid tables only,
//! UTF-8 only, which is all Chrome, Edge, Cốc Cốc, Brave, Opera, Vivaldi
//! and Firefox write. Pages still in the write-ahead log (`-wal`) of a
//! browser that is open, or was not closed cleanly, are read from there.
//!
//! Written here rather than built from SQLite's C sources: a few hundred
//! lines of Rust that the program carries, against a C library and a C
//! compiler for every target, for something that runs once. The format
//! is documented at <https://www.sqlite.org/fileformat2.html>.
//!
//! The files belong to the person, but they may be damaged: every number
//! read from one is checked before it is used, and a loop in the file's
//! pages ends the reading with an error instead of running forever.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// A value of a column.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    pub fn text(&self) -> &str {
        match self {
            Value::Text(t) => t,
            _ => "",
        }
    }

    pub fn int(&self) -> i64 {
        match self {
            Value::Int(i) => *i,
            Value::Real(r) => *r as i64,
            Value::Text(t) => t.trim().parse().unwrap_or(0),
            _ => 0,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        match self {
            Value::Blob(b) => b,
            Value::Text(t) => t.as_bytes(),
            _ => &[],
        }
    }
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("not a database SKANPro can read: {what}"))
}

struct Table {
    name: String,
    root: u32,
    columns: Vec<String>,
    /// The column that is the row's id (`id INTEGER PRIMARY KEY`): SQLite
    /// keeps NULL for it in the row and the value as the row's key.
    rowid_alias: Option<usize>,
}

pub struct Db {
    file: File,
    page_size: usize,
    usable: usize,
    pages: u32,
    /// Pages whose latest committed copy is in the write-ahead log: their
    /// place in it.
    wal: HashMap<u32, u64>,
    wal_file: Option<File>,
    tables: Vec<Table>,
}

/// Deepest a table's tree may go; real ones are a handful deep.
const MAX_DEPTH: usize = 40;

fn be16(b: &[u8], at: usize) -> io::Result<u16> {
    b.get(at..at + 2).map(|s| u16::from_be_bytes([s[0], s[1]])).ok_or_else(|| bad("short page"))
}

fn be32(b: &[u8], at: usize) -> io::Result<u32> {
    b.get(at..at + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| bad("short page"))
}

/// A variable-length integer at `at`: its value and its length.
fn varint(b: &[u8], at: usize) -> io::Result<(u64, usize)> {
    let mut value = 0u64;
    for i in 0..9 {
        let byte = *b.get(at + i).ok_or_else(|| bad("short varint"))?;
        if i == 8 {
            return Ok((value << 8 | u64::from(byte), 9));
        }
        value = value << 7 | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Ok((value, i + 1));
        }
    }
    unreachable!()
}

impl Db {
    /// Open `path` (and its `-wal`, if there is one) for reading.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut head = [0u8; 100];
        file.read_exact(&mut head)?;
        if &head[..16] != b"SQLite format 3\0" {
            return Err(bad("no SQLite header"));
        }
        let page_size = match be16(&head, 16)? {
            1 => 65536,
            n if n >= 512 && n.is_power_of_two() => usize::from(n),
            _ => return Err(bad("page size")),
        };
        let reserved = usize::from(head[20]);
        let usable = page_size.checked_sub(reserved).filter(|u| *u >= 480).ok_or_else(|| bad("reserved space"))?;
        if be32(&head, 56)? > 1 {
            return Err(bad("text is not UTF-8"));
        }
        let length = file.metadata()?.len();
        let mut pages = (length / page_size as u64) as u32;
        let mut wal_path = path.as_os_str().to_owned();
        wal_path.push("-wal");
        let mut db = Self { file, page_size, usable, pages, wal: HashMap::new(), wal_file: None, tables: Vec::new() };
        if let Ok(wal) = File::open(&wal_path) {
            if let Some(size) = db.read_wal(wal)? {
                pages = pages.max(size);
            }
        }
        db.pages = pages;
        db.tables = db.schema()?;
        Ok(db)
    }

    /// Take in the write-ahead log: every frame of its last complete
    /// transaction and those before it, as long as their checksums hold.
    /// Returns the database's size in pages after it, if it has frames.
    fn read_wal(&mut self, mut wal: File) -> io::Result<Option<u32>> {
        let mut head = [0u8; 32];
        if wal.read_exact(&mut head).is_err() {
            return Ok(None);
        }
        let magic = be32(&head, 0)?;
        if magic & !1 != 0x377f_0682 || be32(&head, 8)? as usize != self.page_size {
            return Ok(None);
        }
        let big = magic & 1 == 1;
        let word = |b: &[u8], at: usize| -> u32 {
            let s = [b[at], b[at + 1], b[at + 2], b[at + 3]];
            if big {
                u32::from_be_bytes(s)
            } else {
                u32::from_le_bytes(s)
            }
        };
        let sum = |b: &[u8], mut s: (u32, u32)| -> (u32, u32) {
            for at in (0..b.len()).step_by(8) {
                s.0 = s.0.wrapping_add(word(b, at)).wrapping_add(s.1);
                s.1 = s.1.wrapping_add(word(b, at + 4)).wrapping_add(s.0);
            }
            s
        };
        let mut check = sum(&head[..24], (0, 0));
        if check != (be32(&head, 24)?, be32(&head, 28)?) {
            return Ok(None);
        }
        let salts = (be32(&head, 16)?, be32(&head, 20)?);
        let mut frame = vec![0u8; 24 + self.page_size];
        let mut at = 32u64;
        let mut pending = HashMap::new();
        let mut size = None;
        while wal.read_exact(&mut frame).is_ok() {
            if (be32(&frame, 8)?, be32(&frame, 12)?) != salts {
                break;
            }
            check = sum(&frame[24..], sum(&frame[..8], check));
            if check != (be32(&frame, 16)?, be32(&frame, 20)?) {
                break;
            }
            let page = be32(&frame, 0)?;
            pending.insert(page, at + 24);
            let committed = be32(&frame, 4)?;
            if committed > 0 {
                self.wal.extend(pending.drain());
                size = Some(committed);
            }
            at += frame.len() as u64;
        }
        if !self.wal.is_empty() {
            self.wal_file = Some(wal);
        }
        Ok(size)
    }

    fn page(&self, number: u32) -> io::Result<Vec<u8>> {
        if number == 0 || number > self.pages {
            return Err(bad("page out of range"));
        }
        let mut buf = vec![0u8; self.page_size];
        let (mut file, at) = match (self.wal.get(&number), &self.wal_file) {
            (Some(at), Some(wal)) => (wal, *at),
            _ => (&self.file, (u64::from(number) - 1) * self.page_size as u64),
        };
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// The tables, from the schema on page 1.
    fn schema(&self) -> io::Result<Vec<Table>> {
        let mut tables = Vec::new();
        self.walk(1, 0, &mut |_, record| {
            let get = |i: usize| record.get(i).cloned().unwrap_or(Value::Null);
            if get(0).text() == "table" {
                let sql = get(4);
                let (columns, rowid_alias) = columns_of(sql.text());
                if let Ok(root) = u32::try_from(get(3).int()) {
                    tables.push(Table { name: get(1).text().to_string(), root, columns, rowid_alias });
                }
            }
            true
        })?;
        Ok(tables)
    }

    /// The names of the tables.
    pub fn table_names(&self) -> Vec<&str> {
        self.tables.iter().map(|t| t.name.as_str()).collect()
    }

    /// Whether `table` has a column `column`.
    pub fn has_column(&self, table: &str, column: &str) -> bool {
        self.tables.iter().find(|t| t.name.eq_ignore_ascii_case(table)).is_some_and(|t| t.columns.iter().any(|c| c.eq_ignore_ascii_case(column)))
    }

    /// Hand each row of `table` to `each`, with the values of `columns` in
    /// that order (NULL for a column the table does not have). `each`
    /// returns false to stop.
    pub fn rows(&self, table: &str, columns: &[&str], mut each: impl FnMut(&[Value]) -> bool) -> io::Result<()> {
        let t = self.tables.iter().find(|t| t.name.eq_ignore_ascii_case(table)).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no table {table}")))?;
        let picks: Vec<Option<usize>> = columns.iter().map(|c| t.columns.iter().position(|n| n.eq_ignore_ascii_case(c))).collect();
        let mut out = vec![Value::Null; columns.len()];
        self.walk(t.root, 0, &mut |rowid, record| {
            for (slot, pick) in out.iter_mut().zip(&picks) {
                *slot = match pick {
                    Some(i) if Some(*i) == t.rowid_alias => Value::Int(rowid),
                    Some(i) => record.get(*i).cloned().unwrap_or(Value::Null),
                    None => Value::Null,
                };
            }
            each(&out)
        })
        .map(|_| ())
    }

    /// Walk the table tree under `page`, handing each row to `each`.
    /// Returns false when `each` asked to stop.
    fn walk(&self, number: u32, depth: usize, each: &mut dyn FnMut(i64, Vec<Value>) -> bool) -> io::Result<bool> {
        if depth > MAX_DEPTH {
            return Err(bad("tree too deep (a loop?)"));
        }
        let page = self.page(number)?;
        let start = if number == 1 { 100 } else { 0 };
        let kind = *page.get(start).ok_or_else(|| bad("short page"))?;
        let cells = usize::from(be16(&page, start + 3)?);
        match kind {
            0x0d => {
                for i in 0..cells {
                    let at = usize::from(be16(&page, start + 8 + 2 * i)?);
                    let (rowid, record) = self.leaf_cell(&page, at)?;
                    if !each(rowid, record) {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            0x05 => {
                for i in 0..cells {
                    let at = usize::from(be16(&page, start + 12 + 2 * i)?);
                    if !self.walk(be32(&page, at)?, depth + 1, each)? {
                        return Ok(false);
                    }
                }
                self.walk(be32(&page, start + 8)?, depth + 1, each)
            }
            _ => Err(bad("not a table page")),
        }
    }

    /// The row in a table leaf's cell at `at`: its id and its values.
    fn leaf_cell(&self, page: &[u8], at: usize) -> io::Result<(i64, Vec<Value>)> {
        let (size, n) = varint(page, at)?;
        let (rowid, m) = varint(page, at + n)?;
        let size = usize::try_from(size).map_err(|_| bad("row size"))?;
        if size > 64 << 20 {
            return Err(bad("row too big"));
        }
        let body = at + n + m;
        let u = self.usable;
        let x = u - 35;
        let local = if size <= x {
            size
        } else {
            let min = (u - 12) * 32 / 255 - 23;
            let k = min + (size - min) % (u - 4);
            if k <= x {
                k
            } else {
                min
            }
        };
        let mut payload = page.get(body..body + local).ok_or_else(|| bad("cell past its page"))?.to_vec();
        if local < size {
            let mut next = be32(page, body + local)?;
            let most = size.div_ceil(u - 4) + 1;
            let mut hops = 0;
            while payload.len() < size {
                hops += 1;
                if next == 0 || hops > most {
                    return Err(bad("overflow chain"));
                }
                let over = self.page(next)?;
                next = be32(&over, 0)?;
                let take = (size - payload.len()).min(u - 4);
                payload.extend_from_slice(&over[4..4 + take]);
            }
        }
        Ok((rowid as i64, record(&payload)?))
    }
}

/// The values of a record (a row's payload).
fn record(b: &[u8]) -> io::Result<Vec<Value>> {
    let (head_len, n) = varint(b, 0)?;
    let head_len = usize::try_from(head_len).map_err(|_| bad("record header"))?;
    if head_len > b.len() {
        return Err(bad("record header"));
    }
    let mut types = Vec::new();
    let mut at = n;
    while at < head_len {
        let (t, n) = varint(b, at)?;
        types.push(t);
        at += n;
    }
    let mut body = head_len;
    let mut values = Vec::with_capacity(types.len());
    for t in types {
        let len = match t {
            0 | 8 | 9 => 0,
            1..=4 => t as usize,
            5 => 6,
            6 | 7 => 8,
            10 | 11 => return Err(bad("serial type")),
            t => ((t - 12) / 2) as usize,
        };
        let bytes = b.get(body..body + len).ok_or_else(|| bad("record past its end"))?;
        let int = || bytes.iter().fold(if bytes.first().is_some_and(|b| b & 0x80 != 0) { -1i64 } else { 0 }, |acc, b| acc << 8 | i64::from(*b));
        values.push(match t {
            0 => Value::Null,
            1..=6 => Value::Int(int()),
            7 => Value::Real(f64::from_bits(u64::from_be_bytes(bytes.try_into().map_err(|_| bad("real"))?))),
            8 => Value::Int(0),
            9 => Value::Int(1),
            t if t % 2 == 0 => Value::Blob(bytes.to_vec()),
            _ => Value::Text(String::from_utf8_lossy(bytes).into_owned()),
        });
        body += len;
    }
    Ok(values)
}

/// The columns of a `CREATE TABLE` statement, and which one is the row's
/// id. Table constraints (`PRIMARY KEY (a, b)`, `UNIQUE ...`) are not
/// columns.
fn columns_of(sql: &str) -> (Vec<String>, Option<usize>) {
    let (Some(open), Some(close)) = (sql.find('('), sql.rfind(')')) else { return (Vec::new(), None) };
    if close <= open {
        return (Vec::new(), None);
    }
    let inner = &sql[open + 1..close];
    let mut parts = Vec::new();
    let (mut depth, mut from, mut quote) = (0i32, 0usize, None::<char>);
    for (i, c) in inner.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '[') => quote = Some(']'),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(&inner[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[from..]);
    let mut columns = Vec::new();
    let mut alias = None;
    for part in parts {
        let part = part.trim();
        let upper = part.to_ascii_uppercase();
        if ["PRIMARY ", "UNIQUE", "CHECK", "FOREIGN ", "CONSTRAINT "].iter().any(|k| upper.starts_with(k)) {
            continue;
        }
        let name: String = match part.chars().next() {
            Some(q @ ('"' | '`' | '[')) => {
                let end = if q == '[' { ']' } else { q };
                part[1..].split(end).next().unwrap_or("").to_string()
            }
            _ => part.split_whitespace().next().unwrap_or("").to_string(),
        };
        if name.is_empty() {
            continue;
        }
        let words: Vec<&str> = upper.split_whitespace().collect();
        if words.get(1) == Some(&"INTEGER") && upper.contains("PRIMARY KEY") && !upper.contains(" DESC") {
            alias = Some(columns.len());
        }
        columns.push(name);
    }
    (columns, alias)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    /// A database made by the real SQLite (Python's), so the reader is
    /// checked against what SQLite writes, not against itself.
    fn made_by_sqlite(name: &str, script: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("skanpro-sqlite-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join("db");
        let program = format!("import sqlite3,sys\ncon=sqlite3.connect(sys.argv[1])\n{script}\n");
        let ran = Command::new("python3").arg("-I").arg("-c").arg(&program).arg(&path).status().ok()?;
        ran.success().then_some(path)
    }

    #[test]
    fn reads_rows_big_rows_and_many_pages() {
        let Some(path) = made_by_sqlite(
            "rows",
            "con.execute('PRAGMA page_size=1024')\n\
             con.execute('CREATE TABLE logins (origin_url VARCHAR NOT NULL, username_value VARCHAR, password_value BLOB, date_created INTEGER NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, UNIQUE (origin_url, username_value))')\n\
             con.execute('CREATE TABLE meta(key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR)')\n\
             con.executemany('INSERT INTO logins (origin_url, username_value, password_value, date_created) VALUES (?,?,?,?)', [('https://s%d.example/' % i, 'u%d' % i, bytes([i % 256]) * (i * 7 % 3000), -i * 1000003) for i in range(1, 2001)])\n\
             con.execute(\"INSERT INTO meta VALUES ('version', '41')\")\n\
             con.execute('ALTER TABLE logins ADD COLUMN later INTEGER DEFAULT 5')\n\
             con.commit()",
        ) else {
            eprintln!("no python3 with sqlite3 here: skipped");
            return;
        };
        let db = Db::open(&path).unwrap();
        assert!(db.table_names().contains(&"logins"));
        assert!(db.has_column("logins", "PASSWORD_VALUE"));
        let mut seen = 0;
        db.rows("logins", &["id", "origin_url", "username_value", "password_value", "date_created", "nothing"], |row| {
            seen += 1;
            let i = row[0].int();
            assert_eq!(row[1].text(), format!("https://s{i}.example/"));
            assert_eq!(row[2].text(), format!("u{i}"));
            assert_eq!(row[3].bytes(), vec![(i % 256) as u8; (i * 7 % 3000) as usize].as_slice(), "row {i}");
            assert_eq!(row[4].int(), -i * 1_000_003);
            assert_eq!(row[5], Value::Null);
            true
        })
        .unwrap();
        assert_eq!(seen, 2000);
        let mut version = String::new();
        db.rows("meta", &["key", "value"], |row| {
            if row[0].text() == "version" {
                version = row[1].text().to_string();
            }
            true
        })
        .unwrap();
        assert_eq!(version, "41");
        // Stopping early stops.
        let mut n = 0;
        db.rows("logins", &["id"], |_| {
            n += 1;
            n < 10
        })
        .unwrap();
        assert_eq!(n, 10);
        assert!(db.rows("nope", &["x"], |_| true).is_err());
    }

    #[test]
    fn reads_what_is_still_in_the_write_ahead_log() {
        // A second connection keeps the log from being folded back in when
        // the writer closes, as a browser that is still open would.
        let Some(path) = made_by_sqlite(
            "wal",
            "con.execute('PRAGMA journal_mode=WAL')\n\
             con.execute('PRAGMA wal_autocheckpoint=0')\n\
             con.execute('CREATE TABLE urls (id INTEGER PRIMARY KEY, url LONGVARCHAR, title LONGVARCHAR, visit_count INTEGER)')\n\
             con.commit()\n\
             con.execute(\"INSERT INTO urls (url, title, visit_count) VALUES ('https://a.example/', 'A', 3)\")\n\
             con.commit()\n\
             con.execute(\"UPDATE urls SET title='A2' WHERE id=1\")\n\
             con.execute(\"INSERT INTO urls (url, title, visit_count) VALUES ('https://b.example/', 'B', 1)\")\n\
             con.commit()\n\
             import shutil\n\
             shutil.copy(sys.argv[1], sys.argv[1] + '.copy')\n\
             shutil.copy(sys.argv[1] + '-wal', sys.argv[1] + '.copy-wal')",
        ) else {
            return;
        };
        let copy = path.with_file_name("db.copy");
        assert!(std::fs::metadata(copy.with_file_name("db.copy-wal")).unwrap().len() > 32, "the log has frames");
        let db = Db::open(&copy).unwrap();
        let mut rows = Vec::new();
        db.rows("urls", &["id", "url", "title", "visit_count"], |row| {
            rows.push((row[0].int(), row[1].text().to_string(), row[2].text().to_string(), row[3].int()));
            true
        })
        .unwrap();
        assert_eq!(rows, vec![(1, "https://a.example/".into(), "A2".into(), 3), (2, "https://b.example/".into(), "B".into(), 1)]);
    }

    #[test]
    fn a_file_that_is_not_one_is_refused() {
        let dir = std::env::temp_dir().join(format!("skanpro-sqlite-{}-bad", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad");
        std::fs::write(&path, vec![7u8; 4096]).unwrap();
        assert!(Db::open(&path).is_err());
        let mut fake = b"SQLite format 3\0".to_vec();
        fake.extend_from_slice(&[0x10, 0x00]);
        fake.resize(4096, 0);
        fake[100] = 0x0d;
        fake[103] = 0xff; // 255 cells pointing nowhere
        std::fs::write(&path, &fake).unwrap();
        assert!(Db::open(&path).is_err());
    }

    #[test]
    fn columns_come_from_the_statement() {
        let (cols, alias) = columns_of("CREATE TABLE \"moz_places\" (id INTEGER PRIMARY KEY, url LONGVARCHAR, \"title\" TEXT, [weird name] INT DEFAULT (1, 2), visit_count INTEGER DEFAULT 0, UNIQUE(url), PRIMARY KEY(x))");
        assert_eq!(cols, ["id", "url", "title", "weird name", "visit_count"]);
        assert_eq!(alias, Some(0));
        assert_eq!(columns_of("CREATE TABLE t (a TEXT, b INTEGER PRIMARY KEY DESC)").1, None);
        assert_eq!(columns_of("nonsense").0, Vec::<String>::new());
    }

    #[test]
    fn varints_and_records() {
        assert_eq!(varint(&[0x7f], 0).unwrap(), (127, 1));
        assert_eq!(varint(&[0x81, 0x00], 0).unwrap(), (128, 2));
        assert_eq!(varint(&[0xff; 9], 0).unwrap().1, 9);
        assert!(varint(&[0x81], 0).is_err());
        // header 4 bytes: [4, int8, text "hi", int 1]
        let rec = [4u8, 1, 17, 9, 0xfe, b'h', b'i'];
        assert_eq!(record(&rec).unwrap(), vec![Value::Int(-2), Value::Text("hi".into()), Value::Int(1)]);
    }
}
