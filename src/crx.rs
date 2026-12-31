//! Установка из магазина Chrome: скачать пакет, проверить подпись, распаковать в папку данных браузера.
use std::path::{Path, PathBuf};

use serde_json::Value;
use windows::{
    Win32::{
        Networking::WinHttp::*,
        Security::Cryptography::*,
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    profile,
    webview::base64,
};

type Res<T> = Result<T, String>;

const MAX_PACK: usize = 150 << 20;
const MAX_FILES: usize = 400 << 20;
const STORE: &str = "https://clients2.google.com";
const BROKEN: &str = "пакет повреждён";

/// Скачанное и проверенное расширение, которое ждёт согласия
pub struct Pack {
    pub id: String,
    pub dir: PathBuf,
    /// Обновление уже установленного
    pub update: bool,
}

/// Проверки подставляют вместо магазина свой сервер; в релизной сборке это невозможно
fn fake() -> Option<String> {
    if cfg!(debug_assertions) { std::env::var("VIOLET_STORE").ok() } else { None }
}

/// Номер расширения, если это его страница в магазине Chrome
pub fn shop_id(url: &str) -> Option<&str> {
    let store = ["https://chromewebstore.google.com/detail/", "https://chrome.google.com/webstore/detail/"];
    let path = store.iter().find_map(|s| url.strip_prefix(s)).or_else(|| url.strip_prefix(&format!("{}/detail/", fake()?)))?;
    path.split(['?', '#']).next()?.split('/').find(|s| is_id(s))
}

pub fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Работает в отдельном потоке. `root` — папка, где лежат все расширения из магазина
pub fn fetch(id: &str, engine: &str, root: &Path, update: bool) -> Res<Pack> {
    let base = fake().unwrap_or_else(|| STORE.into());
    let url = format!("{base}/service/update2/crx?response=redirect&prodversion={engine}&acceptformat=crx2,crx3&x=id%3D{id}%26uc");
    let data = download(&url)?;
    let (key, zip) = verify(&data, id)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let dir = root.join(format!("{id}-{stamp}"));
    let done = unzip(zip, &dir).and_then(|()| prepare(&dir, key));
    if let Err(e) = done {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(Pack { id: id.into(), dir, update })
}

/// Ключ в manifest.json сохраняет расширению его номер из магазина: на нём держатся настройки и связь с сайтами
fn prepare(dir: &Path, key: &[u8]) -> Res<()> {
    let mut m = profile::read_json(&dir.join("manifest.json")).ok_or("в пакете нет manifest.json")?;
    if m.get("theme").is_some() {
        return Err("это тема оформления Chrome, у Lumi темы свои".into());
    }
    if m.get("app").is_some() {
        return Err("это приложение Chrome, движок их не поддерживает".into());
    }
    m.as_object_mut().ok_or(BROKEN)?.insert("key".into(), base64(key).into());
    std::fs::write(dir.join("manifest.json"), m.to_string()).map_err(|e| e.to_string())
}

/// К чему расширение получит доступ — человеческими словами
pub fn powers(m: &Value) -> Vec<String> {
    let strings = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
    let asked = strings(&m["permissions"]);
    let mut sites: Vec<String> = strings(&m["host_permissions"]);
    sites.extend(asked.iter().filter(|p| p.contains("://") || *p == "<all_urls>").cloned());
    sites.extend(m["content_scripts"].as_array().into_iter().flatten().flat_map(|c| strings(&c["matches"])));
    let mut hosts: Vec<String> = sites.iter().map(|p| p.split_once("://").map_or("*", |(_, r)| r.split('/').next().unwrap_or("*")).trim_start_matches("*.").to_owned()).collect();
    hosts.sort_unstable();
    hosts.dedup();
    let mut out = vec![];
    if hosts.iter().any(|h| h == "*") {
        out.push("Видеть и менять всё на любых сайтах, включая то, что ты вводишь".into());
    } else if !hosts.is_empty() {
        let more = hosts.len().saturating_sub(3);
        out.push(format!("Видеть и менять данные на {}{}", hosts[..hosts.len().min(3)].join(", "), if more > 0 { format!(" и ещё {more}") } else { String::new() }));
    }
    for (name, text) in [
        ("debugger", "Полностью управлять страницами"),
        ("nativeMessaging", "Общаться с программами на компьютере"),
        ("proxy", "Менять настройки прокси"),
        ("tabs", "Видеть адреса открытых вкладок"),
        ("history", "Читать и менять историю движка"),
        ("downloads", "Управлять загрузками"),
        ("clipboardRead", "Читать буфер обмена"),
        ("geolocation", "Узнавать, где ты находишься"),
        ("management", "Управлять другими расширениями"),
    ] {
        if asked.iter().any(|p| p == name) {
            out.push(text.into());
        }
    }
    out
}

// ---- загрузка

struct Net(*mut core::ffi::c_void);
impl Drop for Net {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn download(url: &str) -> Res<Vec<u8>> {
    request(url, MAX_PACK, None, None)
}

/// Таблица стилей с чужого сайта: без cookies и паролей, и ничего, кроме CSS
pub fn css(url: &str) -> Option<String> {
    request(url, 4 << 20, Some("text/css"), None).ok().map(|d| String::from_utf8_lossy(&d).into_owned())
}

/// Любой файл известного вида; пустой `kind` — вид не важен. Ничего о пользователе не отправляет
pub fn get(url: &str, limit: usize, kind: &str) -> Res<Vec<u8>> {
    request(url, limit, Some(kind), None)
}

/// Отправить поля формы и получить ответ
pub fn post(url: &str, form: &str, limit: usize, kind: &str) -> Res<Vec<u8>> {
    request(url, limit, Some(kind), Some(form))
}

/// Список правил для блокировщика рекламы
pub fn plain(url: &str) -> Option<String> {
    request(url, 24 << 20, Some("text/plain"), None).ok().map(|d| String::from_utf8_lossy(&d).into_owned())
}

/// `only` — вид содержимого, который согласны принять; такие запросы идут от имени страницы, поэтому ничего о пользователе не несут
fn request(url: &str, limit: usize, only: Option<&str>, form: Option<&str>) -> Res<Vec<u8>> {
    let url = url.split('#').next().unwrap_or(url);
    let fail = |e: windows::core::Error| format!("магазин не отвечает ({:#x})", e.code().0);
    let open = |h: *mut core::ffi::c_void| if h.is_null() { Err(fail(windows::core::Error::from_thread())) } else { Ok(Net(h)) };
    let (scheme, rest) = url.split_once("://").ok_or(BROKEN)?;
    let (host, path) = rest.split_at(rest.find('/').ok_or(BROKEN)?);
    let secure = scheme == "https";
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| BROKEN)?),
        None => (host, if secure { 443 } else { 80 }),
    };
    unsafe {
        let session = open(WinHttpOpen(w!("Mozilla/5.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let link = open(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
        // Перенаправление с https на http WinHTTP по умолчанию не выполняет
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let ask = open(WinHttpOpenRequest(link.0, if form.is_some() { w!("POST") } else { w!("GET") }, &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        if only.is_some() {
            let _ = WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000);
            let off = (WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION).to_le_bytes();
            WinHttpSetOption(Some(ask.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off)).map_err(fail)?;
            // Сжатый ответ WinHTTP распакует сам
            let _ = WinHttpSetOption(Some(ask.0), WINHTTP_OPTION_DECOMPRESSION, Some(&(WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_le_bytes()));
        }
        let head: Vec<u16> = "Content-Type: application/x-www-form-urlencoded;charset=utf-8".encode_utf16().collect();
        let body = form.unwrap_or("");
        WinHttpSendRequest(ask.0, form.map(|_| &head[..]), form.map(|f| f.as_ptr().cast()), body.len() as u32, body.len() as u32, 0).map_err(fail)?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut()).map_err(fail)?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut status).cast()), &mut size, std::ptr::null_mut()).map_err(fail)?;
        match status {
            200 => {}
            204 | 404 => return Err("магазин не отдаёт его для этой версии движка".into()),
            _ => return Err(format!("магазин ответил ошибкой {status}")),
        }
        if let Some(only) = only {
            let (mut kind, mut size) = ([0u16; 128], 256u32);
            WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_CONTENT_TYPE, PCWSTR::null(), Some(kind.as_mut_ptr().cast()), &mut size, std::ptr::null_mut()).map_err(fail)?;
            if !String::from_utf16_lossy(&kind[..size as usize / 2]).trim().to_ascii_lowercase().starts_with(only) {
                return Err("не тот вид содержимого".into());
            }
        }
        let (mut data, mut part) = (vec![], vec![0u8; 64 * 1024]);
        loop {
            let mut n = 0u32;
            WinHttpReadData(ask.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n).map_err(fail)?;
            if n == 0 {
                return Ok(data);
            }
            data.extend_from_slice(&part[..n as usize]);
            if data.len() > limit {
                return Err("пакет слишком большой".into());
            }
        }
    }
}

// ---- подпись

fn u16at(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn u32at(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Поля protobuf, у которых значение — строка байтов; другие в заголовке CRX не встречаются
fn fields(mut d: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    fn number(d: &mut &[u8]) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let (&b, rest) = d.split_first()?;
            *d = rest;
            n |= u64::from(b & 127) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    }
    let mut out = vec![];
    while !d.is_empty() {
        let tag = number(&mut d)?;
        let len = usize::try_from(number(&mut d)?).ok()?;
        if tag & 7 != 2 || len > d.len() {
            return None;
        }
        let (v, rest) = d.split_at(len);
        out.push((tag >> 3, v));
        d = rest;
    }
    Some(out)
}

pub fn sha256(d: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut out) };
    out
}

/// Номер расширения — это начало хеша его ключа, записанное буквами a–p
fn id_of(hash: &[u8]) -> String {
    hash[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

/// Пакет подписан ключом именно этого расширения? Возвращает ключ и сам архив
fn verify<'a>(d: &'a [u8], id: &str) -> Res<(&'a [u8], &'a [u8])> {
    if d.get(..4) != Some(b"Cr24") || u32at(d, 4) != Some(3) {
        return Err("магазин прислал пакет незнакомого вида".into());
    }
    let len = u32at(d, 8).ok_or(BROKEN)?;
    let body = &d[12..];
    if len > body.len() {
        return Err(BROKEN.into());
    }
    let (head, zip) = body.split_at(len);
    let head = fields(head).ok_or(BROKEN)?;
    let signed = head.iter().find(|f| f.0 == 10000).ok_or(BROKEN)?.1;
    let crx_id = fields(signed).and_then(|f| f.into_iter().find(|f| f.0 == 1)).ok_or(BROKEN)?.1;
    if crx_id.len() != 16 || id_of(crx_id) != id {
        return Err("магазин прислал другое расширение".into());
    }
    let mut data = b"CRX3 SignedData\0".to_vec();
    data.extend((signed.len() as u32).to_le_bytes());
    data.extend(signed);
    data.extend(zip);
    let hash = sha256(&data);
    for (_, proof) in head.iter().filter(|f| f.0 == 2) {
        let Some(p) = fields(proof) else { continue };
        let get = |n| p.iter().find(|f| f.0 == n).map(|f| f.1);
        if let (Some(key), Some(sign)) = (get(1), get(2))
            && sha256(key)[..16] == *crx_id
        {
            return if rsa(key, &hash, sign) { Ok((key, zip)) } else { Err("подпись не сходится, такой пакет ставить нельзя".into()) };
        }
    }
    Err("в пакете нет подписи автора".into())
}

fn rsa(key: &[u8], hash: &[u8], sign: &[u8]) -> bool {
    unsafe {
        let mut info: *mut CERT_PUBLIC_KEY_INFO = std::ptr::null_mut();
        let mut size = 0u32;
        if CryptDecodeObjectEx(X509_ASN_ENCODING, X509_PUBLIC_KEY_INFO, key, CRYPT_DECODE_ALLOC_FLAG, None, Some((&raw mut info).cast()), &mut size).is_err() {
            return false;
        }
        let mut k = BCRYPT_KEY_HANDLE::default();
        let ok = CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, CRYPT_IMPORT_PUBLIC_KEY_FLAGS(0), None, &mut k).is_ok();
        let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(info.cast())));
        if !ok {
            return false;
        }
        let pad = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
        let good = BCryptVerifySignature(k, Some((&raw const pad).cast()), hash, sign, BCRYPT_PAD_PKCS1).is_ok();
        let _ = BCryptDestroyKey(k);
        good
    }
}

// ---- архив

/// Путь внутри папки расширения или `None`, если имя пытается из неё выйти
fn inside(name: &str) -> Option<PathBuf> {
    let bad = |p: &str| p.is_empty() || p == "." || p == ".." || p.ends_with(['.', ' ']) || p.contains(|c: char| c.is_control() || "\\:*?\"<>|".contains(c));
    let name = name.strip_suffix('/').unwrap_or(name);
    (!name.split('/').any(bad)).then(|| name.split('/').collect())
}

fn unzip(d: &[u8], dir: &Path) -> Res<()> {
    let end = (0..=d.len().saturating_sub(22)).rev().take(66_000).find(|&i| d[i..].starts_with(b"PK\x05\x06")).ok_or(BROKEN)?;
    let (count, mut at) = (u16at(d, end + 10).ok_or(BROKEN)?, u32at(d, end + 16).ok_or(BROKEN)?);
    let mut total = 0usize;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for _ in 0..count {
        let e = d.get(at..).filter(|e| e.starts_with(b"PK\x01\x02")).ok_or(BROKEN)?;
        let get = |i| u32at(e, i).ok_or(BROKEN);
        let short = |i| u16at(e, i).ok_or(BROKEN);
        let (flags, method, crc, packed, size, local) = (short(8)?, short(10)?, get(16)?, get(20)?, get(24)?, get(42)?);
        let name_len = short(28)?;
        let name = std::str::from_utf8(e.get(46..46 + name_len).ok_or(BROKEN)?).map_err(|_| BROKEN)?;
        at += 46 + name_len + short(30)? + short(32)?;
        // Служебную папку магазина движок в распакованном виде не принимает
        if name.split('/').next() == Some("_metadata") {
            continue;
        }
        let path = dir.join(inside(name).ok_or("в пакете недопустимое имя файла")?);
        let io = |e: std::io::Error| format!("не удалось распаковать: {e}");
        if name.ends_with('/') {
            std::fs::create_dir_all(path).map_err(io)?;
            continue;
        }
        total += size;
        if flags & 1 != 0 || total > MAX_FILES {
            return Err(BROKEN.into());
        }
        let from = local.checked_add(30).and_then(|s| Some(s + u16at(d, local + 26)? + u16at(d, local + 28)?)).ok_or(BROKEN)?;
        let raw = d.get(from..).and_then(|r| r.get(..packed)).ok_or(BROKEN)?;
        let data = match method {
            0 => raw.to_vec(),
            8 => inflate(raw, size).ok_or(BROKEN)?,
            _ => return Err(BROKEN.into()),
        };
        if data.len() != size || crc32(&data) as usize != crc {
            return Err(BROKEN.into());
        }
        std::fs::create_dir_all(path.parent().unwrap_or(dir)).map_err(io)?;
        std::fs::write(path, data).map_err(io)?;
    }
    Ok(())
}

fn crc32(d: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        *t = (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 });
    }
    !d.iter().fold(!0, |c, b| table[((c ^ u32::from(*b)) & 255) as usize] ^ (c >> 8))
}

struct Bits<'a> {
    d: &'a [u8],
    at: usize,
}
impl Bits<'_> {
    fn bit(&mut self) -> Option<usize> {
        let b = self.d.get(self.at >> 3)? >> (self.at & 7) & 1;
        self.at += 1;
        Some(b as usize)
    }
    fn take(&mut self, n: usize) -> Option<usize> {
        (0..n).try_fold(0, |v, i| Some(v | self.bit()? << i))
    }
}

/// Код Хаффмана: сколько слов каждой длины и сами слова по порядку
struct Huffman {
    count: [usize; 16],
    words: Vec<u16>,
}
impl Huffman {
    fn new(len: &[u8]) -> Self {
        let mut count = [0; 16];
        len.iter().for_each(|l| count[*l as usize] += 1);
        count[0] = 0;
        let mut words: Vec<u16> = (0..len.len() as u16).filter(|i| len[*i as usize] > 0).collect();
        words.sort_by_key(|i| len[*i as usize]);
        Self { count, words }
    }
    fn read(&self, b: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0, 0, 0);
        for n in &self.count[1..] {
            code |= b.bit()?;
            if code < first + n {
                return self.words.get(index + code - first).map(|w| *w as usize);
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }
}

/// Распаковка deflate (RFC 1951); больше `limit` байтов не выдаёт
fn inflate(d: &[u8], limit: usize) -> Option<Vec<u8>> {
    const LEN: [usize; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LEN_BITS: [usize; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut b = Bits { d, at: 0 };
    let mut out: Vec<u8> = vec![];
    loop {
        let last = b.bit()? == 1;
        let (words, far) = match b.take(2)? {
            0 => {
                let at = b.at.div_ceil(8);
                let n = u16at(d, at)?;
                if n ^ 0xFFFF != u16at(d, at + 2)? || out.len() + n > limit {
                    return None;
                }
                out.extend(d.get(at + 4..at + 4 + n)?);
                b.at = (at + 4 + n) * 8;
                if last {
                    return Some(out);
                }
                continue;
            }
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                (Huffman::new(&l), Huffman::new(&[5; 30]))
            }
            2 => {
                let (n, m, c) = (b.take(5)? + 257, b.take(5)? + 1, b.take(4)? + 4);
                let mut l = [0u8; 19];
                for i in &ORDER[..c] {
                    l[*i] = b.take(3)? as u8;
                }
                let h = Huffman::new(&l);
                let mut l: Vec<u8> = vec![];
                while l.len() < n + m {
                    let (v, times) = match h.read(&mut b)? {
                        16 => (*l.last()?, 3 + b.take(2)?),
                        17 => (0, 3 + b.take(3)?),
                        18 => (0, 11 + b.take(7)?),
                        v => (v as u8, 1),
                    };
                    l.extend(std::iter::repeat_n(v, times));
                }
                (Huffman::new(&l[..n]), Huffman::new(l.get(n..n + m)?))
            }
            _ => return None,
        };
        loop {
            match words.read(&mut b)? {
                w @ 0..256 => out.push(w as u8),
                256 => break,
                w => {
                    let n = LEN.get(w - 257)? + b.take(LEN_BITS[w - 257])?;
                    let f = far.read(&mut b)?;
                    let dist = if f < 4 { f + 1 } else if f < 30 { ((2 + (f & 1)) << (f / 2 - 1)) + 1 + b.take(f / 2 - 1)? } else { return None };
                    let from = out.len().checked_sub(dist)?;
                    if out.len() + n > limit {
                        return None;
                    }
                    for i in from..from + n {
                        out.push(out[i]);
                    }
                }
            }
            if out.len() > limit {
                return None;
            }
        }
        if last {
            return Some(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shop_pages() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(shop_id(&format!("https://chromewebstore.google.com/detail/ublock/{id}?hl=ru")), Some(id));
        assert_eq!(shop_id(&format!("https://chromewebstore.google.com/detail/{id}")), Some(id));
        assert_eq!(shop_id(&format!("https://chromewebstore.google.com.evil.com/detail/{id}")), None);
        assert_eq!(shop_id(&format!("https://evil.com/?https://chromewebstore.google.com/detail/{id}")), None);
        assert_eq!(shop_id("https://chromewebstore.google.com/category/extensions"), None);
    }

    #[test]
    fn names_stay_inside() {
        assert_eq!(inside("a/b.js"), Some(["a", "b.js"].iter().collect()));
        for bad in ["../a", "a/../../b", "/a", "a\\b", "c:/a", "a//b", "a.", ""] {
            assert_eq!(inside(bad), None, "{bad}");
        }
    }

    #[test]
    fn inflates() {
        assert_eq!(inflate(&[0x4b, 0x4c, 0x4a, 0x4e, 0x84, 0x21, 0x00], 12), Some(b"abcabcabcabc".to_vec()));
        assert_eq!(inflate(&[0x4b, 0x4c, 0x4a, 0x4e, 0x84, 0x21, 0x00], 5), None);
        assert_eq!(inflate(&[1, 2, 0, 0xfd, 0xff, b'h', b'i'], 2), Some(b"hi".to_vec()));
        assert_eq!(inflate(&[0x4b, 0x4c], 9), None);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn explains_powers() {
        assert_eq!(powers(&json!({"host_permissions": ["*://*/*"], "permissions": ["tabs", "storage"]})).len(), 2);
        assert_eq!(powers(&json!({"content_scripts": [{"matches": ["https://*.a.com/*", "https://b.ru/x"]}]})), ["Видеть и менять данные на a.com, b.ru"]);
        assert!(powers(&json!({"permissions": ["storage"]})).is_empty());
    }
}
