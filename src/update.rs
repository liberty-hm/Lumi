//! Обновление Lumi: новый выпуск ищется на GitHub, скачивается заранее и ставится по кнопке.
//! Файл принимаем, только если его подписал ключ автора: взломанной страницы выпусков для подмены мало.
use std::path::{Path, PathBuf};

use serde_json::Value;
use windows::{
    Win32::Security::Cryptography::*,

};

use crate::crx;

/// Открытая половина ключа, 64 байта в шестнадцатеричном виде; создаёт tools/key.mjs
const KEY: &str = include_str!("update.pub");
const SETUP: &str = "Lumi-Setup.exe";
const MAX: usize = 100 << 20;

pub struct Ready {
    pub version: String,
    pub file: PathBuf,
}

/// Проверки подставляют свой сервер и свой ключ; в релизной сборке это невозможно
fn test(name: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(name).ok() } else { None }
}

/// Откуда брать выпуски; пусто — обновлений нет
pub fn source() -> Option<String> {
    test("VIOLET_UPDATE").or_else(|| {
        let repo = env!("CARGO_PKG_REPOSITORY").strip_prefix("https://github.com/")?.trim_end_matches('/');
        Some(format!("https://api.github.com/repos/{repo}/releases/latest"))
    })
}

fn parts(v: &str) -> Option<[u32; 3]> {
    let mut it = v.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let all = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(all)
}

fn newer(v: &str, than: &str) -> bool {
    matches!((parts(v), parts(than)), (Some(a), Some(b)) if a > b)
}

/// Работает в отдельном потоке. `Ok(None)` — новее ничего нет
pub fn look(dir: &Path) -> Result<Option<Ready>, String> {
    let url = source().ok_or("обновлений у этой сборки нет")?;
    let offline = |_| "не получилось связаться с GitHub".to_owned();
    let v: Value = crx::get(&url, 4 << 20, "application/json").map_err(offline).and_then(|d| serde_json::from_slice(&d).map_err(|_| "GitHub ответил непонятно".into()))?;
    let version = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_owned();
    if !newer(&version, env!("CARGO_PKG_VERSION")) {
        let _ = std::fs::remove_dir_all(dir);
        return Ok(None);
    }
    let asset = |name: &str| v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == name).and_then(|a| a["browser_download_url"].as_str()).ok_or("в новом выпуске нет файла установки");
    let (setup, sign) = (asset(SETUP)?, asset(&format!("{SETUP}.sig"))?);
    let sign = crx::get(sign, 4096, "").map_err(offline)?;
    let file = dir.join(format!("Lumi-Setup-{version}.exe"));
    // Уже скачан раньше, но на диске его могли испортить
    if !std::fs::read(&file).is_ok_and(|d| genuine(&version, &d, &sign)) {
        let _ = std::fs::remove_dir_all(dir);
        let data = crx::get(setup, MAX, "").map_err(offline)?;
        if !genuine(&version, &data, &sign) {
            return Err("подпись новой версии не сходится, ставить её нельзя".into());
        }
        std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&file, &data)).map_err(|e| format!("новая версия не сохранилась: {e}"))?;
    }
    Ok(Some(Ready { version, file }))
}

fn bytes(hex: &str) -> Option<Vec<u8>> {
    let h = hex.trim();
    (h.is_ascii() && h.len() % 2 == 0).then(|| (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok()).collect())?
}

/// Подписаны номер версии и сам файл: старый выпуск за новый не выдать
fn genuine(version: &str, data: &[u8], sign: &[u8]) -> bool {
    let mut all = format!("Lumi {version}\n").into_bytes();
    all.extend(data);
    check(&test("VIOLET_UPDATE_KEY").unwrap_or(KEY.into()), &crx::sha256(&all), sign)
}

/// ECDSA P-256: ключ — X и Y подряд, подпись — r и s подряд
fn check(key: &str, hash: &[u8], sign: &[u8]) -> bool {
    let Some(key) = bytes(key).filter(|k| k.len() == 64 && sign.len() == 64) else { return false };
    let mut blob = BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes().to_vec();
    blob.extend(32u32.to_le_bytes());
    blob.extend(key);
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() {
            return false;
        }
        let good = BCryptVerifySignature(k, None, hash, sign, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(k);
        good
    }
}

/// Запускает установку: она сама закроет Lumi, поставит новую версию и откроет её с теми же вкладками
pub fn run(r: &Ready) -> std::io::Result<()> {
    std::process::Command::new(&r.file).arg("--update").spawn().map(drop)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("v0.10.0", "0.9.9") && newer("1.0.0", "0.99.99"));
        assert!(!newer("0.1.0", "0.1.0") && !newer("0.0.9", "0.1.0") && !newer("мусор", "0.1.0") && !newer("1.0", "0.1.0") && !newer("1.0.0.1", "0.1.0"));
    }

    #[test]
    fn key_is_whole_and_junk_is_refused() {
        assert_eq!(bytes(KEY).map(|k| k.len()), Some(64));
        assert!(!genuine("1.0.0", b"file", &[7; 64]) && !genuine("1.0.0", b"file", b""));
    }
}
