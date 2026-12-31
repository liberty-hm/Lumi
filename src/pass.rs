//! Пароли сайтов. Хранятся под защитой Windows, как и коды входа. Интерфейс видит только сайт и имя,
//! а сам пароль уходит либо на свой же сайт по щелчку, либо на экран после PIN или отпечатка.
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{input, otp, store::Store, webview::base64};

const MOST: usize = 10_000;
const LONG: usize = 1000;

#[derive(Clone, PartialEq, Debug)]
pub struct Pass {
    id: u64,
    pub site: String,
    pub user: String,
    pub password: String,
}

/// Введённое на странице входа. Предлагаем сохранить, только когда вход удался
pub struct Typed {
    pub site: String,
    pub user: String,
    pub password: String,
    /// Регистрация или смена пароля: после них сайт часто снова просит войти
    pub fresh: bool,
    pub at: Instant,
}

/// Вопрос «Сохранить пароль?»
pub struct Offer {
    pub n: u64,
    pub tab: u64,
    pub typed: Typed,
    pub known: bool,
}

impl Typed {
    pub fn stale(&self) -> bool {
        self.at.elapsed() > Duration::from_secs(300)
    }
}

pub struct Passes {
    list: Vec<Pass>,
    next: u64,
    /// Сайты, на которых просили не спрашивать
    pub never: Vec<String>,
}

impl Passes {
    pub fn load(store: &Store) -> Self {
        let mut p = Passes { list: vec![], next: 1, never: store.get("pass_never").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() };
        if let Some(blob) = store.get("pass").filter(|b| !b.is_empty()) {
            match otp::unbase64(&blob).and_then(|b| otp::guard(&b, false)).and_then(|b| serde_json::from_slice(&b).ok()) {
                Some(v) => { p.merge(&v); }
                // Чужая учётная запись: прочитать нельзя, но и затирать нельзя
                None => { let _ = store.set(&format!("pass_unread_{}", otp::now()), &blob).and_then(|()| store.set("pass", "")); }
            }
        }
        p
    }

    fn json(&self) -> Value {
        self.list.iter().map(|p| json!({"site": p.site, "user": p.user, "password": p.password})).collect()
    }

    /// Меняет список и записывает; если запись не удалась, всё остаётся как было
    fn change<T>(&mut self, store: &Store, f: impl FnOnce(&mut Self) -> T) -> Result<T, String> {
        let before = self.list.clone();
        let out = f(self);
        let done = otp::guard(self.json().to_string().as_bytes(), true).ok_or("Windows не смогла зашифровать пароли")
            .and_then(|b| store.set("pass", &base64(&b)).map_err(|_| "Не удалось записать пароли на диск"));
        match done {
            Ok(()) => Ok(out),
            Err(e) => {
                self.list = before;
                Err(e.into())
            }
        }
    }

    /// Добавляет или меняет; `false`, если такой уже есть или данные не годятся
    fn put(&mut self, site: &str, user: &str, password: &str) -> bool {
        let (site, user) = (site.trim().to_lowercase(), user.trim());
        if site.is_empty() || password.is_empty() || [site.as_str(), user, password].iter().any(|s| s.len() > LONG) {
            return false;
        }
        if let Some(p) = self.list.iter_mut().find(|p| p.site == site && p.user == user) {
            let new = p.password != password;
            p.password = password.into();
            return new;
        }
        if self.list.len() >= MOST {
            return false;
        }
        self.list.push(Pass { id: self.next, site, user: user.into(), password: password.into() });
        self.next += 1;
        true
    }

    /// Уже сохранённые пароли главнее тех, что в файле
    fn merge(&mut self, v: &Value) -> usize {
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
        v.as_array().into_iter().flatten().filter(|v| {
            let (site, user) = (text(v, "site"), text(v, "user"));
            !self.list.iter().any(|p| p.site == site && p.user == user) && self.put(&site, &user, &text(v, "password"))
        }).count()
    }

    pub fn names(&self) -> Vec<Value> {
        let mut list: Vec<&Pass> = self.list.iter().collect();
        list.sort_by(|a, b| (&a.site, &a.user).cmp(&(&b.site, &b.user)));
        list.iter().map(|p| json!({"id": p.id, "site": p.site, "user": p.user})).collect()
    }

    pub fn get(&self, id: u64) -> Option<&Pass> {
        self.list.iter().find(|p| p.id == id)
    }

    /// Подходящие открытой странице: сайт должен совпасть целиком, а соединение быть защищённым
    pub fn here(&self, url: &str) -> Vec<Value> {
        let host = input::host(url).to_lowercase();
        self.list.iter().filter(|p| otp::safe(url) && p.site == host).map(|p| json!({"id": p.id, "user": p.user})).collect()
    }

    /// Нужно ли предлагать: `None` — нет, `Some(true)` — пароль этого имени сменился.
    /// Форма смены пароля имени обычно не знает: берём его у единственной записи
    pub fn wanted(&self, t: &mut Typed) -> Option<bool> {
        if self.never.contains(&t.site) {
            return None;
        }
        let mine: Vec<&Pass> = self.list.iter().filter(|p| p.site == t.site).collect();
        if t.user.is_empty() && let [one] = mine[..] {
            t.user = one.user.clone();
        }
        match mine.iter().find(|p| p.user == t.user) {
            Some(p) if p.password == t.password => None,
            found => Some(found.is_some()),
        }
    }

    pub fn keep(&mut self, store: &Store, site: &str, user: &str, password: &str) -> Result<bool, String> {
        self.change(store, |p| p.put(site, user, password))
    }

    pub fn remove(&mut self, store: &Store, id: u64) -> Result<(), String> {
        self.change(store, |p| p.list.retain(|p| p.id != id))
    }

    pub fn set_never(&mut self, store: &Store, site: &str, on: bool) {
        self.never.retain(|s| s != site);
        if on {
            self.never.push(site.into());
        }
        let _ = store.set("pass_never", &json!(self.never).to_string());
    }

    pub fn export(&self, password: &str) -> Result<String, String> {
        otp::pack("pass", &self.json(), password)
    }

    pub fn import(&mut self, store: &Store, file: &str, password: &str) -> Result<usize, String> {
        let v = otp::unpack("pass", file, password, "Это не копия паролей Lumi")?;
        self.change(store, |p| p.merge(&v))
    }

    /// Файл CSV, в который пароли сохраняют Chrome, Edge, Firefox и другие
    pub fn import_csv(&mut self, store: &Store, file: &str) -> Result<usize, String> {
        let mut rows = csv(file.trim_start_matches('\u{feff}')).into_iter();
        let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|c| c.trim().to_lowercase()).collect();
        let at = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
        let (Some(url), Some(user), Some(pass)) = (at(&["url", "login_uri", "website"]), at(&["username", "login_username", "login"]), at(&["password", "login_password"])) else {
            return Err("Это не файл с паролями из браузера".into());
        };
        let list: Value = rows.filter_map(|r| {
            let url = r.get(url)?;
            let web = ["https://", "http://"].iter().any(|s| url.starts_with(s));
            web.then(|| json!({"site": input::host(url).to_lowercase(), "user": r.get(user).map_or("", |s| s.trim()), "password": r.get(pass)}))
        }).collect();
        self.change(store, |p| p.merge(&list))
    }
}

/// Строки и поля CSV: в кавычках могут быть запятые, переносы и удвоенные кавычки
fn csv(s: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted, mut it) = (vec![], vec![], String::new(), false, s.chars().peekable());
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.next_if_eq(&'"').is_some() => cell.push('"'),
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::open(Path::new(":memory:")).unwrap()
    }
    use std::path::Path;
    fn typed(user: &str, password: &str) -> Typed {
        Typed { site: "site.ru".into(), user: user.into(), password: password.into(), fresh: false, at: Instant::now() }
    }

    #[test]
    fn kept_encrypted_and_only_for_its_site() {
        let s = store();
        let mut p = Passes::load(&s);
        assert_eq!(p.keep(&s, "site.ru", "кот", "секрет-1"), Ok(true));
        assert!(!s.get("pass").unwrap().contains("site.ru"));
        assert_eq!(Passes::load(&s).list, p.list);
        for (url, n) in [("https://site.ru/login", 1), ("https://www.site.ru/", 1), ("http://site.ru/", 0), ("https://evil.site.ru/", 0), ("https://site.ru.evil.com/", 0), ("https://site.ru:8443/", 0), ("https://a@evil.com/site.ru", 0)] {
            assert_eq!(p.here(url).len(), n, "{url}");
        }
        // Нечитаемое не теряется
        s.set("pass", "AAAA").unwrap();
        assert!(Passes::load(&s).list.is_empty() && s.get("pass") == Some(String::new()));
    }

    #[test]
    fn asks_only_when_needed() {
        let s = store();
        let mut p = Passes::load(&s);
        assert_eq!(p.wanted(&mut typed("кот", "1")), Some(false));
        p.keep(&s, "site.ru", "кот", "1").unwrap();
        assert_eq!(p.wanted(&mut typed("кот", "1")), None);
        assert_eq!(p.wanted(&mut typed("кот", "2")), Some(true));
        let mut nameless = typed("", "3");
        assert_eq!((p.wanted(&mut nameless), nameless.user.as_str()), (Some(true), "кот"));
        p.set_never(&s, "site.ru", true);
        assert_eq!(p.wanted(&mut typed("пёс", "9")), None);
    }

    #[test]
    fn files() {
        let s = store();
        let mut p = Passes::load(&s);
        p.keep(&s, "a.com", "я", "старый").unwrap();
        let file = "\u{feff}name,url,username,password,note\r\na,https://a.com/x,я,новый,\r\nb,https://www.b.com/,\"и,мя\",\"па\"\"роль\n2\",\r\napp,android://x@y/,u,p,\r\n";
        assert_eq!(p.import_csv(&s, file), Ok(1));
        assert_eq!((p.list[0].password.as_str(), p.list[1].site.as_str(), p.list[1].user.as_str(), p.list[1].password.as_str()), ("старый", "b.com", "и,мя", "па\"роль\n2"));
        assert!(p.import_csv(&s, "мусор").is_err() && p.import_csv(&s, "").is_err());
        let copy = p.export("пароль-пароль").unwrap();
        assert!(!copy.contains("b.com"));
        let mut other = Passes::load(&store());
        assert!(other.import(&s, &copy, "не тот").is_err());
        assert_eq!(other.import(&s, &copy, "пароль-пароль"), Ok(2));
    }
}
