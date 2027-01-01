//! Коды входа (TOTP, RFC 6238): ключи, их хранение под защитой Windows и резервная копия под паролем.
//! Ключи не покидают этот файл: интерфейс получает только готовые коды.
use std::{
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use windows::{
    Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability},
    Win32::{
        Foundation::{HANDLE, HGLOBAL, HLOCAL, HWND, LocalFree},
        Security::Cryptography::*,
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            WinRT::IUserConsentVerifierInterop,
        },
    },
    core::{HSTRING, PCWSTR, factory, w},
};
use windows_future::IAsyncOperation;

use crate::{input, store::Store, webview::{Bus, base64}};

/// Сколько не переспрашивать после подтверждения
const OPEN_FOR: Duration = Duration::from_secs(300);
const ROUNDS: u64 = 600_000;
const MOST: usize = 500;

#[derive(Clone, PartialEq, Debug)]
struct Key {
    id: u64,
    issuer: String,
    name: String,
    /// Сайт, где ключ получили или уже вставляли его код
    site: String,
    secret: Vec<u8>,
    /// 1, 256 или 512
    sha: u64,
    digits: u32,
    period: u64,
}

pub struct Otp {
    keys: Vec<Key>,
    next: u64,
    /// Спрашивать PIN или отпечаток
    pub lock: bool,
    /// Все ключи есть в резервной копии
    pub saved: bool,
    until: Option<Instant>,
    asking: Option<(Value, Receiver<Result<(), &'static str>>)>,
}

impl Otp {
    pub fn load(store: &Store) -> Self {
        let mut o = Otp { keys: vec![], next: 1, lock: store.get("otp_lock").as_deref() == Some("1"), saved: store.get("otp_saved").as_deref() == Some("1"), until: None, asking: None };
        if let Some(blob) = store.get("otp").filter(|b| !b.is_empty()) {
            match unbase64(&blob).and_then(|b| guard(&b, false)).and_then(|b| serde_json::from_slice(&b).ok()) {
                Some(v) => { o.merge(&v); }
                // Другая учётная запись или перенесённая папка: прочитать нельзя, но и затирать чужое нельзя
                None => { let _ = store.set(&format!("otp_unread_{}", now()), &blob).and_then(|()| store.set("otp", "")); }
            }
        }
        o
    }

    fn save(&mut self, store: &Store) -> Result<(), String> {
        let blob = guard(self.json().to_string().as_bytes(), true).ok_or("Windows не смогла зашифровать ключи")?;
        store.set("otp", &base64(&blob)).map_err(|_| "Не удалось записать ключи на диск".to_owned())
    }

    fn mark_saved(&mut self, store: &Store, saved: bool) {
        self.saved = saved;
        let _ = store.set("otp_saved", if saved { "1" } else { "0" });
    }

    fn json(&self) -> Value {
        self.keys.iter().map(|k| json!({"issuer": k.issuer, "name": k.name, "site": k.site, "secret": base32(&k.secret), "sha": k.sha, "digits": k.digits, "period": k.period})).collect()
    }

    /// Добавляет ключи, которых ещё нет; возвращает, сколько добавил
    fn merge(&mut self, v: &Value) -> usize {
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").chars().take(200).collect::<String>();
        v.as_array().into_iter().flatten().filter(|v| {
            unbase32(v["secret"].as_str().unwrap_or("")).is_some_and(|secret| self.push(Key {
                id: 0, issuer: text(v, "issuer"), name: text(v, "name"), site: text(v, "site"), secret,
                sha: v["sha"].as_u64().unwrap_or(1), digits: v["digits"].as_u64().unwrap_or(6) as u32, period: v["period"].as_u64().unwrap_or(30),
            }))
        }).count()
    }

    fn push(&mut self, mut k: Key) -> bool {
        let good = !k.secret.is_empty() && k.secret.len() <= 256 && (6..=8).contains(&k.digits) && (10..=300).contains(&k.period) && [1, 256, 512].contains(&k.sha);
        if !good || self.keys.len() >= MOST || self.keys.iter().any(|o| o.secret == k.secret) {
            return false;
        }
        k.id = self.next;
        self.next += 1;
        self.keys.push(k);
        true
    }

    /// Ссылка otpauth://, перенос из Google Authenticator или сам ключ. Возвращает, что сказать, и номер нового ключа
    pub fn add(&mut self, store: &Store, text: &str, issuer: &str, name: &str, site: &str) -> Result<(String, Option<u64>), String> {
        let (list, note) = read(text, issuer, name)?;
        let (all, first, before) = (list.len(), self.next, self.keys.clone());
        let mut titles = vec![];
        for mut k in list {
            if all == 1 {
                k.site = site.into();
            }
            if k.issuer.is_empty() {
                k.issuer = [site, &k.name, "Без названия"].into_iter().find(|s| !s.is_empty()).unwrap_or_default().into();
            }
            let title = k.issuer.clone();
            if self.push(k) {
                titles.push(title);
            }
        }
        if titles.is_empty() {
            return Err(if all == 1 { "Этот ключ уже есть".into() } else { format!("Все эти ключи уже есть.{note}") });
        }
        // Не записалось — значит, и не добавилось: иначе ключ пропал бы вместе с окном
        if let Err(e) = self.save(store) {
            self.keys = before;
            return Err(e);
        }
        self.mark_saved(store, false);
        let said = if let [one] = &titles[..] { format!("Добавлено: {one}{}{note}", if note.is_empty() { "" } else { "." }) } else { format!("Добавлено ключей: {}.{note}", titles.len()) };
        Ok((said, (titles.len() == 1).then_some(first)))
    }

    pub fn edit(&mut self, store: &Store, id: u64, issuer: &str, name: &str) -> Result<(), String> {
        if let Some(k) = self.keys.iter_mut().find(|k| k.id == id).filter(|_| !issuer.trim().is_empty()) {
            (k.issuer, k.name) = (issuer.trim().chars().take(200).collect(), name.trim().chars().take(200).collect());
        }
        self.save(store)
    }

    pub fn remove(&mut self, store: &Store, id: u64) -> Result<(), String> {
        let before = self.keys.clone();
        self.keys.retain(|k| k.id != id);
        self.save(store).inspect_err(|_| self.keys = before)
    }

    /// Код вставили на этом сайте: дальше узнаём его точно
    pub fn learn(&mut self, store: &Store, id: u64, host: &str) {
        if let Some(k) = self.keys.iter_mut().find(|k| k.id == id && k.site != host) {
            k.site = host.into();
            let _ = self.save(store);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn names(&self) -> Vec<Value> {
        let mut list: Vec<&Key> = self.keys.iter().collect();
        list.sort_by_key(|k| (k.issuer.to_lowercase(), k.name.to_lowercase()));
        list.iter().map(|k| json!({"id": k.id, "issuer": k.issuer, "name": k.name, "site": k.site})).collect()
    }

    pub fn code(&self, id: u64) -> Option<String> {
        self.keys.iter().find(|k| k.id == id).map(|k| k.code(now()))
    }

    /// Коды для окошка; `url` — открытая страница, подходящие к ней стоят первыми
    pub fn codes(&self, url: &str) -> Vec<Value> {
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        let mut list: Vec<(bool, &Key)> = self.keys.iter().map(|k| (k.fits(url), k)).collect();
        list.sort_by_key(|(fits, k)| (!fits, k.issuer.to_lowercase(), k.name.to_lowercase()));
        list.iter().map(|(fits, k)| {
            let whole = k.period * 1000;
            json!({"id": k.id, "issuer": k.issuer, "name": k.name, "site": k.site, "fits": fits, "code": k.code(ms / 1000), "left": whole - ms % whole, "period": whole})
        }).collect()
    }

    // ---- замок

    pub fn open(&self) -> bool {
        !self.lock || self.verified()
    }

    /// PIN или отпечаток только что подтвердили
    pub fn verified(&self) -> bool {
        self.until.is_some_and(|t| t > Instant::now())
    }

    /// Спрашивает PIN или отпечаток, а потом повторяет просьбу `then`
    pub fn ask(&mut self, window: HWND, then: Value, bus: &Bus, test: bool) {
        if self.asking.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let (window, wake) = (window.0 as isize, bus.waker());
        self.asking = Some((then, rx));
        std::thread::spawn(move || {
            // В проверках окно Windows не показываем: ответ задаёт сам тест
            let answer = if test { std::env::var("VIOLET_HELLO").map(drop).map_err(|_| "Не подтверждено") } else { verify(window) };
            let _ = tx.send(answer);
            let _ = wake.send_event(());
        });
    }

    /// Ответ пришёл: просьба, которую можно выполнить, или причина отказа
    pub fn answer(&mut self) -> Option<Result<Value, &'static str>> {
        let got = self.asking.as_ref()?.1.try_recv().ok()?;
        let (then, _) = self.asking.take()?;
        Some(got.map(|()| {
            self.until = Some(Instant::now() + OPEN_FOR);
            then
        }))
    }

    pub fn set_lock(&mut self, store: &Store, on: bool) {
        self.lock = on;
        let _ = store.set("otp_lock", if on { "1" } else { "0" });
    }

    // ---- резервная копия

    pub fn export(&self, password: &str) -> Result<String, String> {
        pack("otp", &self.json(), password)
    }

    pub fn exported(&mut self, store: &Store) {
        self.mark_saved(store, true);
    }

    pub fn import(&mut self, store: &Store, file: &str, password: &str) -> Result<usize, String> {
        let v = unpack("otp", file, password, "Это не копия кодов Lumi")?;
        let before = self.keys.clone();
        let n = self.merge(&v);
        if n > 0 {
            self.save(store).inspect_err(|_| self.keys = before)?;
        }
        Ok(n)
    }
}

impl Key {
    fn code(&self, time: u64) -> String {
        let (alg, len) = match self.sha { 512 => (BCRYPT_HMAC_SHA512_ALG_HANDLE, 64), 256 => (BCRYPT_HMAC_SHA256_ALG_HANDLE, 32), _ => (BCRYPT_HMAC_SHA1_ALG_HANDLE, 20) };
        let mut mac = [0u8; 64];
        if unsafe { BCryptHash(alg, Some(&self.secret), &(time / self.period).to_be_bytes(), &mut mac[..len]) }.is_err() {
            return String::new();
        }
        let at = usize::from(mac[len - 1] & 15);
        let n = u32::from_be_bytes([mac[at] & 127, mac[at + 1], mac[at + 2], mac[at + 3]]);
        format!("{:0w$}", n % 10u32.pow(self.digits), w = self.digits as usize)
    }

    /// Подходит ли ключ открытой странице. Код вставляется только по щелчку, и адрес при этом виден
    fn fits(&self, url: &str) -> bool {
        let host = input::host(url);
        if !safe(url) {
            return false;
        }
        let (Some(main), plain) = (main_domain(host), |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>()) else { return self.site == host };
        if !self.site.is_empty() {
            return self.site == host || main_domain(&self.site) == Some(main);
        }
        // «GitHub» подходит к github.com, но не к github.evil.com
        let word = plain(main.split('.').next().unwrap_or(""));
        !word.is_empty() && (plain(&self.issuer) == word || plain(&self.issuer) == plain(main))
    }
}

/// Адрес, который нельзя подменить по дороге
pub fn safe(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://localhost:")
}

/// `github.com` для `gist.github.com`; `None`, если у поддоменов разные хозяева
fn main_domain(host: &str) -> Option<&str> {
    const SHARED: [&str; 14] = ["github.io", "gitlab.io", "web.app", "firebaseapp.com", "pages.dev", "workers.dev", "vercel.app", "netlify.app", "blogspot.com", "herokuapp.com", "azurewebsites.net", "windows.net", "amazonaws.com", "translate.goog"];
    let dots: Vec<usize> = host.rmatch_indices('.').map(|(i, _)| i).collect();
    let zone = &host[*dots.first()? + 1..];
    if host.contains(':') || zone.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let second = dots.get(1).map_or(host, |i| &host[i + 1..]);
    // co.uk, com.ua и подобные: хозяин указан ещё левее
    let deep = zone.len() == 2 && second.len() - zone.len() - 1 <= 3 && dots.len() > 1;
    let main = if deep { dots.get(2).map_or(host, |i| &host[i + 1..]) } else { second };
    (!SHARED.contains(&main)).then_some(main)
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

// ---- чтение ключей

fn read(text: &str, issuer: &str, name: &str) -> Result<(Vec<Key>, String), String> {
    let text = text.trim();
    let key = |secret, issuer: &str, name: &str| Key { id: 0, issuer: issuer.trim().into(), name: name.trim().into(), site: String::new(), secret, sha: 1, digits: 6, period: 30 };
    if let Some(rest) = text.strip_prefix("otpauth-migration://offline?") {
        let data = rest.split('&').find_map(|p| p.strip_prefix("data=")).and_then(|d| unbase64(&unescape(d))).ok_or("Код переноса повреждён")?;
        return transfer(&data).ok_or_else(|| "Код переноса повреждён".into());
    }
    if let Some(rest) = text.strip_prefix("otpauth://") {
        let (kind, rest) = rest.split_once('/').unwrap_or((rest, ""));
        if !kind.eq_ignore_ascii_case("totp") {
            return Err("Такой вид кодов (по счётчику) не поддерживается".into());
        }
        let (label, query) = rest.split_once('?').unwrap_or((rest, ""));
        let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| unescape(&v.replace('+', " ")));
        let label = unescape(label);
        let (from, name) = label.split_once(':').unwrap_or(("", &label));
        let mut k = key(get("secret").and_then(|s| unbase32(&s)).ok_or("В QR-коде нет ключа")?, &get("issuer").filter(|i| !i.trim().is_empty()).unwrap_or(from.into()), name);
        k.sha = match get("algorithm").unwrap_or_default().to_uppercase().replace('-', "").as_str() { "" | "SHA1" => 1, "SHA256" => 256, "SHA512" => 512, _ => return Err("Сайт просит незнакомый способ расчёта кодов".into()) };
        let number = |k: &str, or: u64, good: std::ops::RangeInclusive<u64>| get(k).map_or(Some(or), |v| v.trim().parse().ok()).filter(|n| good.contains(n));
        (k.digits, k.period) = number("digits", 6, 6..=8).zip(number("period", 30, 10..=300)).map(|(d, p)| (d as u32, p)).ok_or("Сайт просит коды незнакомого вида")?;
        return Ok((vec![k], String::new()));
    }
    let secret = unbase32(text).filter(|s| s.len() >= 5).ok_or("Это не похоже на ключ: в нём только латинские буквы и цифры от 2 до 7")?;
    Ok((vec![key(secret, issuer, name)], String::new()))
}

/// Перенос из Google Authenticator — сообщение protobuf со списком ключей
fn transfer(d: &[u8]) -> Option<(Vec<Key>, String)> {
    let (mut list, mut skipped, mut size, mut index) = (vec![], 0, 1, 0);
    for (n, num, bytes) in fields(d)? {
        match n {
            1 => {
                let mut k = Key { id: 0, issuer: String::new(), name: String::new(), site: String::new(), secret: vec![], sha: 1, digits: 6, period: 30 };
                let mut good = true;
                for (n, num, bytes) in fields(bytes)? {
                    let text = || String::from_utf8_lossy(bytes).into_owned();
                    match n {
                        1 => k.secret = bytes.to_vec(),
                        2 => k.name = text(),
                        3 => k.issuer = text(),
                        4 => match num { 0 | 1 => {} 2 => k.sha = 256, 3 => k.sha = 512, _ => good = false },
                        5 => k.digits = if num == 2 { 8 } else { 6 },
                        6 => good &= num != 1,
                        _ => {}
                    }
                }
                if let Some((from, name)) = k.name.clone().split_once(':') {
                    if k.issuer.is_empty() { k.issuer = from.trim().into(); }
                    k.name = name.trim().into();
                }
                if good && !k.secret.is_empty() { list.push(k) } else { skipped += 1 }
            }
            3 => size = num,
            4 => index = num,
            _ => {}
        }
    }
    let mut note = String::new();
    if skipped > 0 { note += &format!(" Пропущено неподходящих: {skipped}."); }
    if size > 1 { note += &format!(" Это код {} из {size}, остальные считай так же.", index.saturating_add(1)); }
    (!list.is_empty()).then_some((list, note))
}

/// Поля protobuf: номер, число и байты
fn fields(mut d: &[u8]) -> Option<Vec<(u64, u64, &[u8])>> {
    fn number(d: &mut &[u8]) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let (&b, rest) = d.split_first()?;
            *d = rest;
            n |= u64::from(b & 127) << shift;
            if b < 128 { return Some(n); }
        }
        None
    }
    let mut out = vec![];
    while !d.is_empty() {
        let tag = number(&mut d)?;
        let n = number(&mut d)?;
        match tag & 7 {
            0 => out.push((tag >> 3, n, &[][..])),
            2 => {
                let (v, rest) = d.split_at_checked(usize::try_from(n).ok()?)?;
                out.push((tag >> 3, 0, v));
                d = rest;
            }
            _ => return None,
        }
    }
    Some(out)
}

fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let hex = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16));
        if b[i] == b'%' && let (Some(h), Some(l)) = (hex(b.get(i + 1)), hex(b.get(i + 2))) {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const B32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn unbase32(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.trim_end_matches(['=', ' ']).bytes().filter(|c| !b" -\t\r\n".contains(c)) {
        acc = acc << 5 | B32.iter().position(|b| *b == c.to_ascii_uppercase())? as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn base32(d: &[u8]) -> String {
    let (mut out, mut acc, mut bits) = (String::new(), 0u32, 0);
    for b in d {
        acc = acc << 8 | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32[(acc >> bits & 31) as usize] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 { out.push(B32[(acc << (5 - bits) & 31) as usize] as char); }
    out
}

pub fn unbase64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let n = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' | b' ' => 62, b'/' | b'_' => 63, _ => return None };
        acc = acc << 6 | u32::from(n);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

// ---- шифрование

/// Защита Windows (DPAPI): прочитать может только эта учётная запись на этом компьютере
pub fn guard(d: &[u8], lock: bool) -> Option<Vec<u8>> {
    let blob = |d: &[u8]| CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr().cast_mut() };
    // Старое имя браузера здесь — часть шифра: с другим сохранённые ключи не откроются
    let (from, salt, mut to) = (blob(d), blob(b"Violet otp"), CRYPT_INTEGER_BLOB::default());
    unsafe {
        if lock {
            CryptProtectData(&from, PCWSTR::null(), Some(&salt), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        } else {
            CryptUnprotectData(&from, None, Some(&salt), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        std::ptr::write_bytes(to.pbData, 0, to.cbData as usize);
        let _ = LocalFree(Some(HLOCAL(to.pbData.cast())));
        Some(out)
    }
}

/// Резервная копия под паролем; `kind` — что внутри
pub fn pack(kind: &str, what: &Value, password: &str) -> Result<String, String> {
    let bad = || "Windows не смогла зашифровать копию".to_owned();
    let (mut salt, mut nonce) = ([0u8; 16], [0u8; 12]);
    for b in [&mut salt[..], &mut nonce[..]] {
        unsafe { BCryptGenRandom(None, b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|_| bad())?;
    }
    let data = seal(password, &salt, ROUNDS, &nonce, what.to_string().as_bytes(), true).ok_or_else(bad)?;
    Ok(json!({"violet": kind, "v": 1, "rounds": ROUNDS, "salt": base64(&salt), "nonce": base64(&nonce), "data": base64(&data)}).to_string())
}

pub fn unpack(kind: &str, file: &str, password: &str, alien: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(file).map_err(|_| alien)?;
    let get = |k: &str| v[k].as_str().and_then(unbase64);
    let rounds = v["rounds"].as_u64().filter(|r| (1..=10_000_000).contains(r));
    let (true, Some(rounds), Some(salt), Some(nonce), Some(data)) = (v["violet"] == kind, rounds, get("salt"), get("nonce").filter(|n| n.len() == 12), get("data")) else { return Err(alien.into()) };
    let plain = seal(password, &salt, rounds, &nonce, &data, false).ok_or("Пароль не подошёл или файл повреждён")?;
    serde_json::from_slice(&plain).map_err(|_| alien.into())
}

/// AES-256-GCM, ключ — PBKDF2-SHA256 от пароля. Метка подлинности лежит в конце
fn seal(password: &str, salt: &[u8], rounds: u64, nonce: &[u8], d: &[u8], lock: bool) -> Option<Vec<u8>> {
    let (body, mut tag) = if lock { (d, [0u8; 16]) } else { d.split_last_chunk::<16>().map(|(b, t)| (b, *t))? };
    let mut nonce = nonce.to_vec();
    unsafe {
        let mut key = [0u8; 32];
        BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(password.as_bytes()), Some(salt), rounds, &mut key, 0).ok().ok()?;
        let mut h = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut h, None, &key, 0).ok().ok()?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32, dwInfoVersion: 1,
            pbNonce: nonce.as_mut_ptr(), cbNonce: nonce.len() as u32, pbTag: tag.as_mut_ptr(), cbTag: 16, ..Default::default()
        };
        let (mut out, mut n, pad) = (vec![0u8; body.len()], 0, Some((&raw const info).cast()));
        let r = if lock { BCryptEncrypt(h, Some(body), pad, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) } else { BCryptDecrypt(h, Some(body), pad, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) };
        let _ = BCryptDestroyKey(h);
        r.ok().ok()?;
        if lock { out.extend(tag); }
        Some(out)
    }
}

// ---- Windows

/// Окно Windows с PIN или отпечатком
fn verify(window: isize) -> Result<(), &'static str> {
    let none = "Сначала настрой PIN или Windows Hello в параметрах Windows";
    if UserConsentVerifier::CheckAvailabilityAsync().and_then(|a| a.join()).map_err(|_| none)? != UserConsentVerifierAvailability::Available {
        return Err(none);
    }
    let ask = || -> windows::core::Result<UserConsentVerificationResult> {
        let f = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let op: IAsyncOperation<UserConsentVerificationResult> = unsafe { f.RequestVerificationForWindowAsync(HWND(window as _), &HSTRING::from("Показать коды и пароли в Lumi"))? };
        op.join()
    };
    if ask() == Ok(UserConsentVerificationResult::Verified) { Ok(()) } else { Err("Не подтверждено") }
}

/// Кладёт текст в буфер обмена. Тайное — минуя журнал буфера и синхронизацию с другими устройствами
pub fn copy(window: HWND, text: &str, secret: bool) -> bool {
    let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let hide = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")];
    let hide = hide.iter().filter(|_| secret).map(|name| (unsafe { RegisterClipboardFormatW(*name) }, &[0u8; 4][..]));
    fill(window, hide.chain([(13, &wide[..])]))
}

/// Картинка в двух видах: PNG берут мессенджеры и браузеры, точки без сжатия — все остальные
pub fn copy_picture(window: HWND, png: &[u8], dib: &[u8]) -> bool {
    !png.is_empty() && dib.len() > 40 && fill(window, [(unsafe { RegisterClipboardFormatW(w!("PNG")) }, png), (8, dib)].into_iter())
}

/// Кладёт данные в буфер; удачей считается последний формат, он главный
fn fill<'a>(window: HWND, data: impl Iterator<Item = (u32, &'a [u8])>) -> bool {
    unsafe {
        // Буфер может на мгновение держать другая программа
        if !(0..10).any(|i| { if i > 0 { std::thread::sleep(Duration::from_millis(10)) } OpenClipboard(Some(window)).is_ok() }) {
            return false;
        }
        let put = |format: u32, d: &[u8]| -> windows::core::Result<()> {
            let m: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, d.len())?;
            let p = GlobalLock(m).cast::<u8>();
            if p.is_null() { return Err(windows::core::Error::empty()); }
            std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
            let _ = GlobalUnlock(m);
            SetClipboardData(format, Some(HANDLE(m.0))).map(drop)
        };
        let _ = EmptyClipboard();
        let mut ok = false;
        for (format, d) in data {
            ok = put(format, d).is_ok();
        }
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Otp {
        Otp { keys: vec![], next: 1, lock: false, saved: false, until: None, asking: None }
    }
    fn key(issuer: &str, site: &str) -> Key {
        Key { id: 1, issuer: issuer.into(), name: String::new(), site: site.into(), secret: b"12345678901234567890".to_vec(), sha: 1, digits: 8, period: 30 }
    }

    #[test]
    fn rfc6238() {
        let k = |sha, len: usize| Key { sha, secret: b"1234567890".iter().cycle().take(len).copied().collect(), ..key("", "") };
        for (time, a, b, c) in [(59, "94287082", "46119246", "90693936"), (1111111109, "07081804", "68084774", "25091201"), (20000000000, "65353130", "77737706", "47863826")] {
            assert_eq!([k(1, 20).code(time), k(256, 32).code(time), k(512, 64).code(time)], [a, b, c]);
        }
    }

    #[test]
    fn reads_links_and_keys() {
        let (k, _) = read("otpauth://totp/ACME%20Co:john%40example.com?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&issuer=ACME%20Co&algorithm=SHA256&digits=8&period=60", "", "").unwrap();
        assert_eq!((k[0].issuer.as_str(), k[0].name.as_str(), k[0].sha, k[0].digits, k[0].period), ("ACME Co", "john@example.com", 256, 8, 60));
        assert_eq!(read(" jbsw y3dp-ehpk3pxp ", "Сайт", "я").unwrap().0[0].secret, b"Hello!\xde\xad\xbe\xef");
        for bad in ["", "otpauth://hotp/a?secret=JBSWY3DPEHPK3PXP", "otpauth://totp/a", "otpauth://totp/a?secret=JBSWY3DP&digits=99", "otpauth://totp/a?secret=JBSWY3DP&algorithm=MD5", "ключ", "https://example.com", "otpauth-migration://offline?data=AAAA", "otpauth-migration://offline?data=Cv8"] {
            assert!(read(bad, "", "").is_err(), "{bad}");
        }
        for d in [&b"a"[..], b"ab", b"abc", b"abcd", b"abcde", &[0, 255, 7]] {
            assert_eq!(unbase32(&base32(d)).unwrap(), d);
            assert_eq!(unbase64(&base64(d)).unwrap(), d);
        }
    }

    #[test]
    fn google_transfer() {
        let part = |n: u8, d: &[u8]| [&[n << 3 | 2, d.len() as u8], d].concat();
        let one = [part(1, b"Hello!\xde\xad\xbe\xef"), part(2, b"Example:alice@google.com"), part(3, b"Example"), vec![0x20, 1, 0x28, 1, 0x30, 2]].concat();
        let hotp = [part(1, b"xx"), vec![0x30, 1]].concat();
        let all = [part(1, &one), part(1, &hotp), vec![0x10, 1, 0x18, 2, 0x20, 0]].concat();
        let link = format!("otpauth-migration://offline?data={}", base64(&all).replace('+', "%2B").replace('/', "%2F").replace('=', "%3D"));
        let (k, note) = read(&link, "", "").unwrap();
        assert_eq!((k.len(), k[0].issuer.as_str(), k[0].name.as_str(), k[0].secret.as_slice()), (1, "Example", "alice@google.com", &b"Hello!\xde\xad\xbe\xef"[..]));
        assert!(note.contains("1 из 2") && note.contains("неподходящих: 1"));
    }

    #[test]
    fn sites() {
        for (issuer, site, url, yes) in [
            ("GitHub", "", "https://github.com/login", true), ("GitHub", "", "https://github.evil.com/", false), ("GitHub", "", "https://github.io.evil.com/", false),
            ("GitHub", "", "https://evil.github.io/", false), ("GitHub", "", "http://github.com/", false), ("Google", "", "https://accounts.google.com/x", true),
            ("Amazon", "", "https://www.amazon.co.uk/", true), ("Моё", "id.site.ru", "https://login.site.ru/", true), ("GitHub", "site.ru", "https://github.com/", false),
            ("x", "a.github.io", "https://b.github.io/", false), ("x", "a.github.io", "https://a.github.io/", true), ("", "", "https://github.com/", false), ("co", "", "https://evil.co.uk/", false),
        ] {
            assert_eq!(key(issuer, site).fits(url), yes, "{issuer} {site} {url}");
        }
    }

    #[test]
    fn backup_and_guard() {
        let mut o = empty();
        o.push(key("GitHub", "github.com"));
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let file = o.export("пароль-пароль").unwrap();
        assert!(!file.contains("GitHub") && !file.contains(&base32(b"12345678901234567890")));
        let mut other = empty();
        assert!(other.import(&store, &file, "не тот пароль").is_err() && other.is_empty());
        assert!(other.import(&store, "{}", "x").is_err());
        assert_eq!(other.import(&store, &file, "пароль-пароль"), Ok(1));
        assert_eq!(other.keys, o.keys);
        assert_eq!(other.import(&store, &file, "пароль-пароль"), Ok(0));
        // Записано зашифрованным и читается обратно
        assert!(!store.get("otp").unwrap().contains("GitHub"));
        assert_eq!(Otp::load(&store).keys, o.keys);
        // Нечитаемое не теряется
        store.set("otp", "AAAA").unwrap();
        assert!(Otp::load(&store).is_empty());
        assert!(store.get("otp") == Some(String::new()));
    }
}
