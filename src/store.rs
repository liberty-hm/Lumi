//! История, сессия и настройки в SQLite, встроенном в Windows (winsqlite3.dll).
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::{Path, PathBuf},
    ptr,
    time::SystemTime,
};

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "system" {
    fn sqlite3_open(path: *const c_char, db: *mut *mut c_void) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
    fn sqlite3_errcode(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, n: c_int, st: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_bind_text(st: *mut c_void, i: c_int, s: *const c_char, n: c_int, free: isize) -> c_int;
    fn sqlite3_step(st: *mut c_void) -> c_int;
    fn sqlite3_column_count(st: *mut c_void) -> c_int;
    fn sqlite3_column_text(st: *mut c_void, i: c_int) -> *const u8;
    fn sqlite3_column_bytes(st: *mut c_void, i: c_int) -> c_int;
    fn sqlite3_finalize(st: *mut c_void) -> c_int;
}

use crate::input::{host, is_search};

const ROW: c_int = 100;
const DONE: c_int = 101;
const TRANSIENT: isize = -1;

pub struct Store(*mut c_void);

pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub icon: String,
    pub pinned: bool,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        let c = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let mut db = ptr::null_mut();
        let rc = unsafe { sqlite3_open(c.as_ptr(), &mut db) };
        let store = Store(db);
        if rc != 0 {
            return Err(store.error());
        }
        unsafe { sqlite3_busy_timeout(db, 2000) };
        for sql in [
            "PRAGMA journal_mode=WAL",
            "PRAGMA synchronous=NORMAL",
            // hay — заголовок и адрес в нижнем регистре: LIKE в SQLite не понимает регистр кириллицы
            "CREATE TABLE IF NOT EXISTS history(url TEXT PRIMARY KEY, title TEXT NOT NULL, hay TEXT NOT NULL, visits INTEGER NOT NULL, last INTEGER NOT NULL)",
            "CREATE TABLE IF NOT EXISTS session(pos INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, icon TEXT NOT NULL)",
            "CREATE TABLE IF NOT EXISTS bookmarks(url TEXT PRIMARY KEY, title TEXT NOT NULL, icon TEXT NOT NULL)",
            "CREATE TABLE IF NOT EXISTS folders(name TEXT PRIMARY KEY)",
            "CREATE TABLE IF NOT EXISTS icons(host TEXT PRIMARY KEY, icon TEXT NOT NULL)",
            // Без них стартовый экран и страница истории каждый раз перебирали бы всё
            "CREATE INDEX IF NOT EXISTS often ON history(visits DESC, last DESC)",
            "CREATE INDEX IF NOT EXISTS lately ON history(last DESC)",
            // Сайты, которые попросили не показывать на стартовом экране
            "CREATE TABLE IF NOT EXISTS hidden(host TEXT PRIMARY KEY)",
            "CREATE TABLE IF NOT EXISTS extensions(id TEXT PRIMARY KEY, dir TEXT NOT NULL)",
            "CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        ] {
            store.run(sql, &[])?;
        }
        // Папки и порядок закладок появились позже самих закладок
        if store.run("SELECT folder FROM bookmarks LIMIT 1", &[]).is_err() {
            store.run("ALTER TABLE bookmarks ADD COLUMN folder TEXT NOT NULL DEFAULT ''", &[])?;
        }
        if store.run("SELECT pos FROM bookmarks LIMIT 1", &[]).is_err() {
            store.run("ALTER TABLE bookmarks ADD COLUMN pos INTEGER NOT NULL DEFAULT 0", &[])?;
        }
        if store.run("SELECT pinned FROM session LIMIT 1", &[]).is_err() {
            store.run("ALTER TABLE session ADD COLUMN pinned TEXT NOT NULL DEFAULT ''", &[])?;
        }
        Ok(store)
    }

    /// Файл есть, но это не база или она повреждена. Занятый файл и нехватка места сюда не относятся
    pub fn spoiled(path: &Path) -> bool {
        let Ok(c) = CString::new(path.to_string_lossy().as_bytes()) else { return false };
        let mut db = ptr::null_mut();
        let rc = unsafe { sqlite3_open(c.as_ptr(), &mut db) };
        let store = Store(db);
        rc == 0 && store.run("SELECT count(*) FROM sqlite_master", &[]).and_then(|_| store.run("PRAGMA quick_check(1)", &[])).map_or_else(|_| matches!(unsafe { sqlite3_errcode(db) }, 11 | 26), |r| r != [["ok"]])
    }

    /// Переименовывает базу вместе с её журналами; отвечает новым именем
    pub fn set_aside(path: &Path) -> Result<PathBuf, String> {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let to = path.with_file_name(format!("broken-{now}.db"));
        std::fs::rename(path, &to).map_err(|e| e.to_string())?;
        for tail in ["-wal", "-shm"] {
            let add = |p: &Path| PathBuf::from(format!("{}{tail}", p.display()));
            let _ = std::fs::rename(add(path), add(&to));
        }
        Ok(to)
    }

    fn error(&self) -> String {
        unsafe { CStr::from_ptr(sqlite3_errmsg(self.0)) }.to_string_lossy().into_owned()
    }

    fn run(&self, sql: &str, args: &[&str]) -> Result<Vec<Vec<String>>, String> {
        unsafe {
            let mut st = ptr::null_mut();
            if sqlite3_prepare_v2(self.0, sql.as_ptr().cast(), sql.len() as c_int, &mut st, ptr::null_mut()) != 0 {
                return Err(self.error());
            }
            for (i, a) in args.iter().enumerate() {
                sqlite3_bind_text(st, i as c_int + 1, a.as_ptr().cast(), a.len() as c_int, TRANSIENT);
            }
            let mut rows = Vec::new();
            let result = loop {
                match sqlite3_step(st) {
                    ROW => rows.push(
                        (0..sqlite3_column_count(st))
                            .map(|i| {
                                let p = sqlite3_column_text(st, i);
                                if p.is_null() {
                                    return String::new();
                                }
                                let bytes = std::slice::from_raw_parts(p, sqlite3_column_bytes(st, i) as usize);
                                String::from_utf8_lossy(bytes).into_owned()
                            })
                            .collect(),
                    ),
                    DONE => break Ok(rows),
                    _ => break Err(self.error()),
                }
            };
            sqlite3_finalize(st);
            result
        }
    }

    pub fn visit(&self, url: &str, title: &str) {
        let hay = format!("{title} {url}").to_lowercase();
        let _ = self.run(
            "INSERT INTO history VALUES(?1,?2,?3,1,strftime('%s','now')) ON CONFLICT(url) DO UPDATE SET title=?2, hay=?3, visits=visits+1, last=strftime('%s','now')",
            &[url, title, &hay],
        );
    }

    pub fn retitle(&self, url: &str, title: &str) {
        let hay = format!("{title} {url}").to_lowercase();
        let _ = self.run("UPDATE history SET title=?2, hay=?3 WHERE url=?1", &[url, title, &hay]);
    }

    /// Пары (адрес, заголовок). Каждое слово запроса должно найтись; пустой запрос — самые частые.
    pub fn search(&self, query: &str, limit: usize) -> Vec<(String, String)> {
        self.find(query, "visits DESC, last DESC", limit)
            .into_iter()
            .map(|[url, title, _]| (url, title))
            .collect()
    }

    /// Частые сайты, каждый один раз: [адрес, сайт, значок]. Открывается главная, если на ней бывали, иначе самая частая страница
    pub fn frequent(&self, limit: usize) -> Vec<[String; 3]> {
        let mut sites: Vec<(String, u64, String)> = vec![];
        let hidden: Vec<String> = self.run("SELECT host FROM hidden", &[]).unwrap_or_default().into_iter().flatten().collect();
        for row in self.run("SELECT url,visits FROM history ORDER BY visits DESC, last DESC LIMIT 500", &[]).unwrap_or_default() {
            let Ok([url, visits]) = <[String; 2]>::try_from(row) else { continue };
            let host = host(&url).to_owned();
            if is_search(&url) || hidden.contains(&host) {
                continue;
            }
            let visits = visits.parse().unwrap_or(1);
            match sites.iter_mut().find(|s| s.0 == host) {
                Some(s) => {
                    s.1 += visits;
                    if url.trim_end_matches('/').ends_with(&host) {
                        s.2 = url;
                    }
                }
                None => sites.push((host, visits, url)),
            }
        }
        sites.sort_by_key(|s| std::cmp::Reverse(s.1));
        sites.truncate(limit);
        let icon = |h: &str| self.run("SELECT icon FROM icons WHERE host=?1", &[h]).ok()?.pop()?.pop();
        sites.into_iter().map(|(host, _, url)| { let i = icon(&host).unwrap_or_default(); [url, host, i] }).collect()
    }

    pub fn set_icon(&self, host: &str, icon: &str) {
        let _ = self.run("INSERT OR REPLACE INTO icons VALUES(?1,?2)", &[host, icon]);
    }

    /// Убирает сайт со стартового экрана или возвращает
    pub fn hide(&self, host: &str, on: bool) {
        let _ = self.run(if on { "INSERT OR IGNORE INTO hidden VALUES(?1)" } else { "DELETE FROM hidden WHERE host=?1" }, &[host]);
    }

    /// Последние посещения: [адрес, заголовок, время в секундах]
    pub fn recent(&self, query: &str, limit: usize) -> Vec<[String; 3]> {
        self.find(query, "last DESC", limit)
    }

    fn find(&self, query: &str, order: &str, limit: usize) -> Vec<[String; 3]> {
        let words: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .take(6)
            .map(|w| format!("%{}%", w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
            .collect();
        // Поиск по словам всё равно читает всё подряд, и порядок из указателя его только замедлил бы
        let plus = if words.is_empty() { "" } else { "+" };
        let filter: String = (1..=words.len()).map(|i| format!(" AND hay LIKE ?{i} ESCAPE '\\'")).collect();
        let sql = format!("SELECT url,title,last FROM history WHERE 1{filter} ORDER BY {plus}{order} LIMIT {limit}");
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        self.run(&sql, &args)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| r.try_into().ok())
            .collect()
    }

    /// Удаляет запись истории, а при `None` — всю историю
    pub fn forget(&self, url: Option<&str>) {
        let _ = match url {
            Some(u) => self.run("DELETE FROM history WHERE url=?1", &[u]),
            None => self.run("DELETE FROM icons", &[]).and_then(|_| self.run("DELETE FROM history", &[])),
        };
    }

    /// Закладки по порядку: [адрес, название, значок, папка]; пустая папка — закладка лежит снаружи
    pub fn bookmarks(&self) -> Vec<[String; 4]> {
        let rows = self.run("SELECT url,title,icon,folder FROM bookmarks ORDER BY pos,rowid", &[]).unwrap_or_default();
        rows.into_iter().filter_map(|r| r.try_into().ok()).collect()
    }

    pub fn folders(&self) -> Vec<String> {
        self.run("SELECT name FROM folders ORDER BY rowid", &[]).unwrap_or_default().into_iter().flatten().collect()
    }

    pub fn is_bookmark(&self, url: &str) -> bool {
        self.run("SELECT 1 FROM bookmarks WHERE url=?1", &[url]).is_ok_and(|r| !r.is_empty())
    }

    pub fn unmark(&self, url: &str) {
        let _ = self.run("DELETE FROM bookmarks WHERE url=?1", &[url]);
    }

    /// Ставит закладку в папку перед закладкой `before`, а если такой нет — в конец. Прежняя с тем же адресом заменяется
    pub fn put_bookmark(&self, [url, title, icon, folder]: [&str; 4], before: &str) -> Result<(), String> {
        self.atomic(|| {
            let mut order: Vec<String> = self.bookmarks().into_iter().map(|[u, ..]| u).filter(|u| u != url).collect();
            let at = order.iter().position(|u| u == before).unwrap_or(order.len());
            order.insert(at, url.into());
            if !folder.is_empty() {
                self.run("INSERT OR IGNORE INTO folders VALUES(?1)", &[folder])?;
            }
            self.run("INSERT OR REPLACE INTO bookmarks(url,title,icon,folder) VALUES(?1,?2,?3,?4)", &[url, title, icon, folder])?;
            for (i, u) in order.iter().enumerate() {
                self.run("UPDATE bookmarks SET pos=CAST(?2 AS INTEGER) WHERE url=?1", &[u, &i.to_string()])?;
            }
            Ok(())
        })
    }

    /// Обновляет значок закладки; возвращает, изменился ли он
    pub fn bookmark_icon(&self, url: &str, icon: &str) -> bool {
        self.run("UPDATE bookmarks SET icon=?2 WHERE url=?1 AND icon<>?2 RETURNING 1", &[url, icon]).is_ok_and(|r| !r.is_empty())
    }

    /// Создаёт папку (`old` пуст), переименовывает или убирает её (`new` пуст): закладки из неё остаются снаружи
    pub fn change_folder(&self, old: &str, new: &str) -> Result<(), String> {
        self.atomic(|| {
            match (old, new) {
                ("", "") => return Ok(()),
                ("", _) => self.run("INSERT INTO folders VALUES(?1)", &[new])?,
                (_, "") => self.run("DELETE FROM folders WHERE name=?1", &[old])?,
                _ => self.run("UPDATE folders SET name=?2 WHERE name=?1", &[old, new])?,
            };
            if !old.is_empty() {
                self.run("UPDATE bookmarks SET folder=?2 WHERE folder=?1", &[old, new])?;
            }
            Ok(())
        })
    }

    /// Всё или ничего
    fn atomic(&self, body: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        self.run("BEGIN IMMEDIATE", &[])?;
        match body() {
            Ok(()) => self.run("COMMIT", &[]).map(drop),
            Err(e) => {
                let _ = self.run("ROLLBACK", &[]);
                Err(e)
            }
        }
    }

    pub fn extension_dir(&self, id: &str) -> Option<String> {
        self.run("SELECT dir FROM extensions WHERE id=?1", &[id]).ok()?.pop()?.pop()
    }

    pub fn extension_dirs(&self) -> Vec<String> {
        self.run("SELECT dir FROM extensions", &[]).unwrap_or_default().into_iter().flatten().collect()
    }
    pub fn forget_extension(&self, id: &str) {
        let _ = self.run("DELETE FROM extensions WHERE id=?1", &[id]);
    }
    pub fn set_extension_dir(&self, id: &str, dir: &str) {
        let _ = self.run("INSERT OR REPLACE INTO extensions VALUES(?1,?2)", &[id, dir]);
    }

    pub fn save_session(&self, tabs: &[SavedTab], active: usize) -> Result<(), String> {
        self.atomic(|| {
            self.run("DELETE FROM session", &[])?;
            for (i, t) in tabs.iter().enumerate() {
                self.run("INSERT INTO session(pos,url,title,icon,pinned) VALUES(?1,?2,?3,?4,?5)", &[&i.to_string(), &t.url, &t.title, &t.icon, if t.pinned { "1" } else { "" }])?;
            }
            self.set("active", &active.to_string())
        })
    }

    pub fn load_session(&self) -> (Vec<SavedTab>, usize) {
        let tabs = self
            .run("SELECT url,title,icon,pinned FROM session ORDER BY pos", &[])
            .unwrap_or_default()
            .into_iter()
            .map(|r| {
                let [url, title, icon, pinned] = r.try_into().unwrap();
                SavedTab { url, title, icon, pinned: pinned == "1" }
            })
            .collect();
        (tabs, self.get("active").and_then(|a| a.parse().ok()).unwrap_or(0))
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.run("INSERT OR REPLACE INTO kv VALUES(?1,?2)", &[key, value]).map(drop)
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.run("SELECT value FROM kv WHERE key=?1", &[key]).ok()?.pop()?.pop()
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoiled_base_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("lumi-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.db");
        drop(Store::open(&path).unwrap());
        assert!(!Store::spoiled(&path));
        std::fs::write(&path, [7; 8192]).unwrap();
        assert!(Store::open(&path).is_err() && Store::spoiled(&path));
        let aside = Store::set_aside(&path).unwrap();
        assert_eq!(std::fs::read(&aside).unwrap(), [7; 8192]);
        assert!(Store::open(&path).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrip() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        s.visit("https://ya.ru/", "Яндекс Карты");
        s.visit("https://a.com/100%_x", "A");
        s.visit("https://a.com/100%_x", "A");
        assert_eq!(s.search("карты ЯНДЕКС", 5)[0].0, "https://ya.ru/");
        assert_eq!(s.search("0%_", 5).len(), 1);
        assert_eq!(s.search("", 5)[0].1, "A");
        assert!(s.search("' OR 1=1 --", 5).is_empty());
        s.retitle("https://a.com/100%_x", "Новый");
        assert_eq!(s.search("новый", 5).len(), 1);

        s.forget(Some("https://ya.ru/"));
        assert_eq!(s.recent("", 9).len(), 1);
        s.forget(None);
        assert!(s.recent("", 9).is_empty());

        let tab = |u: &str| SavedTab { url: u.into(), title: "т'".into(), icon: String::new(), pinned: u == "b" };
        s.save_session(&[tab("1"), tab("2"), tab("3")], 2).unwrap();
        s.save_session(&[tab("b"), tab("a")], 1).unwrap();
        let (tabs, active) = s.load_session();
        assert!(tabs[0].pinned && !tabs[1].pinned);
        assert_eq!((tabs.len(), active, tabs[0].url.as_str(), tabs[1].title.as_str()), (2, 1, "b", "т'"));
    }

    #[test]
    fn frequent_sites() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        for u in ["https://a.com/x", "https://a.com/x", "https://www.a.com/", "https://b.com/y", "https://b.com/y", "https://b.com/y", "https://b.com/z", "https://www.google.com/search?q=1"] {
            s.visit(u, "T");
        }
        s.set_icon("a.com", "i");
        let list = |n| s.frequent(n).into_iter().map(|r| r.join(" ")).collect::<Vec<_>>();
        assert_eq!(list(9), ["https://b.com/y b.com ", "https://www.a.com/ a.com i"]);
        assert_eq!(list(1).len(), 1);
        s.hide("b.com", true);
        assert_eq!(list(9).len(), 1);
        s.hide("b.com", false);
        assert_eq!(list(9).len(), 2);
    }

    #[test]
    fn bookmarks() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        let list = || s.bookmarks().iter().map(|[u, _, _, f]| format!("{u}{f}")).collect::<Vec<_>>().join(" ");
        for u in ["a", "b", "c"] {
            s.put_bookmark([u, "Т", "", ""], "").unwrap();
        }
        s.put_bookmark(["c", "Т", "", ""], "a").unwrap();
        assert_eq!(list(), "c a b");
        s.change_folder("", "П").unwrap();
        assert!(s.change_folder("", "П").is_err() && s.folders() == ["П"]);
        s.put_bookmark(["a", "Имя", "", "П"], "").unwrap();
        assert_eq!(list(), "c b aП");
        s.change_folder("П", "Р").unwrap();
        s.change_folder("", "Я").unwrap();
        assert!(s.change_folder("Р", "Я").is_err());
        assert_eq!((list().as_str(), s.folders().len()), ("c b aР", 2));
        s.change_folder("Р", "").unwrap();
        assert_eq!((list().as_str(), s.folders().len()), ("c b a", 1));
        assert!(s.bookmark_icon("a", "i") && !s.bookmark_icon("a", "i") && !s.bookmark_icon("нет", "i"));
        s.unmark("b");
        assert!(!s.is_bookmark("b") && s.is_bookmark("a"));
    }

    #[test]
    fn old_bookmarks_survive() {
        let path = std::env::temp_dir().join(format!("violet-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let s = Store::open(&path).unwrap();
            for sql in ["DROP TABLE bookmarks", "CREATE TABLE bookmarks(url TEXT PRIMARY KEY, title TEXT NOT NULL, icon TEXT NOT NULL)", "INSERT INTO bookmarks VALUES('x','X','')", "INSERT INTO bookmarks VALUES('y','Y','')"] {
                s.run(sql, &[]).unwrap();
            }
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.bookmarks().iter().map(|b| b[1].as_str()).collect::<Vec<_>>(), ["X", "Y"]);
        drop(s);
        let _ = std::fs::remove_file(&path);
    }
}
