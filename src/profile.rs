//! Профиль WebView2: расширения, очистка данных, загрузки, оформление сайтов.
use std::path::Path;

use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, SIGDN_FILESYSPATH},
    },
    core::{HSTRING, Interface, Result},
};

use crate::{
    settings::Settings,
    webview::{Bus, Ev, base64, flag, text},
};

pub struct Extension {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

pub fn profile<T: Interface>(web: &ICoreWebView2) -> Result<T> {
    unsafe { web.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

/// `dark` — включён тёмный режим: сайты с тёмной версией показывают её
pub fn apply(web: &ICoreWebView2, s: &Settings, dark: bool) -> Result<()> {
    unsafe {
        profile::<ICoreWebView2Profile>(web)?.SetPreferredColorScheme(match if dark { "dark" } else { s.str("pages") } {
            "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            "dark" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        })?;
        profile::<ICoreWebView2Profile3>(web)?.SetPreferredTrackingPreventionLevel(match s.str("tracking") {
            "none" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
            "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
            "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
            _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        })
    }
}

pub fn downloads(web: &ICoreWebView2) -> String {
    profile::<ICoreWebView2Profile>(web).map_or(String::new(), |p| text(|s| unsafe { p.DefaultDownloadFolderPath(s) }))
}

pub fn set_downloads(web: &ICoreWebView2, dir: &str) -> Result<()> {
    unsafe { profile::<ICoreWebView2Profile>(web)?.SetDefaultDownloadFolderPath(&HSTRING::from(dir)) }
}

pub fn clear(web: &ICoreWebView2, cookies: bool, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    let (kinds, done) = if cookies {
        (COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE, "Данные сайтов удалены")
    } else {
        (COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, "Кэш очищен")
    };
    let h = ClearBrowsingDataCompletedHandler::create(Box::new(move |r| {
        bus.send(Ev::Notice(r.map_or_else(|e| format!("Не удалось очистить: {}", e.message()), |()| done.into())));
        Ok(())
    }));
    unsafe { profile::<ICoreWebView2Profile2>(web)?.ClearBrowsingData(kinds, &h) }
}

// ---- расширения

pub fn list_extensions(web: &ICoreWebView2, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
        let mut all = vec![];
        if let Some(list) = list {
            let mut n = 0;
            unsafe { list.Count(&mut n)? };
            for i in 0..n {
                let e = unsafe { list.GetValueAtIndex(i)? };
                all.push(describe(&e));
            }
        }
        bus.send(Ev::Extensions(all));
        Ok(())
    }));
    unsafe { profile::<ICoreWebView2Profile7>(web)?.GetBrowserExtensions(&h) }
}

fn describe(e: &ICoreWebView2BrowserExtension) -> Extension {
    unsafe { Extension { id: text(|p| e.Id(p)), name: text(|p| e.Name(p)), enabled: flag(|p| e.IsEnabled(p)) } }
}

pub fn add_extension(web: &ICoreWebView2, dir: String, bus: &Bus) -> Result<()> {
    let (bus, path) = (bus.clone(), HSTRING::from(&dir));
    let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, e| {
        bus.send(match (r, e) {
            (Ok(()), Some(e)) => Ev::ExtensionAdded(describe(&e), dir),
            (r, _) => Ev::Notice(format!("Расширение не установилось: {}", r.err().map_or("неизвестная ошибка".into(), |e| e.message()))),
        });
        Ok(())
    }));
    unsafe { profile::<ICoreWebView2Profile7>(web)?.AddBrowserExtension(&path, &h) }
}

/// Включает, выключает (`Some`) или удаляет (`None`) расширение, затем присылает свежий список
pub fn change_extension(web: &ICoreWebView2, id: String, enable: Option<bool>, bus: &Bus) -> Result<()> {
    let (web2, bus) = (web.clone(), bus.clone());
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
        let Some(list) = list else { return Ok(()) };
        let mut n = 0;
        unsafe { list.Count(&mut n)? };
        for i in 0..n {
            let e = unsafe { list.GetValueAtIndex(i)? };
            if text(|p| unsafe { e.Id(p) }) != id {
                continue;
            }
            let (web, bus) = (web2.clone(), bus.clone());
            let after = move |r: Result<()>| {
                if let Err(e) = r {
                    bus.send(Ev::Notice(format!("Не получилось: {}", e.message())));
                }
                list_extensions(&web, &bus)
            };
            return unsafe {
                match enable {
                    Some(on) => e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(after))),
                    None => e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(after))),
                }
            };
        }
        Ok(())
    }));
    unsafe { profile::<ICoreWebView2Profile7>(web)?.GetBrowserExtensions(&h) }
}

/// Значок расширения для меню: самый маленький из тех, что не мельче 32 точек, иначе самый крупный
fn icon(dir: &Path, m: &Value) -> Option<String> {
    let mut all: Vec<(u32, &str)> = m["icons"].as_object()?.iter().filter_map(|(size, p)| Some((size.parse().ok()?, p.as_str()?))).collect();
    all.sort_unstable();
    let (_, file) = all.iter().find(|i| i.0 >= 32).or(all.last())?;
    let kind = match file.rsplit('.').next()?.to_ascii_lowercase().as_str() {
        "png" => "png",
        "svg" => "svg+xml",
        "jpg" | "jpeg" => "jpeg",
        "webp" => "webp",
        _ => return None,
    };
    // Файл должен лежать внутри папки расширения
    let (dir, path) = (dir.canonicalize().ok()?, dir.join(file.trim_start_matches('/')).canonicalize().ok()?);
    if !path.starts_with(&dir) || path.metadata().ok()?.len() > 64 * 1024 {
        return None;
    }
    Some(format!("data:image/{kind};base64,{}", base64(&std::fs::read(path).ok()?)))
}

/// Chrome разрешает в manifest.json комментарии, а serde_json — нет
fn strip_comments(s: &str) -> String {
    let (mut out, mut text, mut it) = (String::with_capacity(s.len()), false, s.chars().peekable());
    while let Some(c) = it.next() {
        match (c, it.peek()) {
            ('\\', Some(_)) if text => {
                out.push(c);
                out.extend(it.next());
            }
            ('/', Some('/')) if !text => while it.next_if(|c| *c != '\n').is_some() {},
            ('/', Some('*')) if !text => {
                it.next();
                let mut star = false;
                for c in it.by_ref() {
                    if star && c == '/' {
                        break;
                    }
                    star = c == '*';
                }
            }
            _ => {
                text ^= c == '"';
                out.push(c);
            }
        }
    }
    out
}

pub fn read_json(p: &Path) -> Option<Value> {
    let s = std::fs::read_to_string(p).ok()?;
    let s = s.trim_start_matches('\u{feff}');
    serde_json::from_str(s).or_else(|_| serde_json::from_str(&strip_comments(s))).ok()
}

/// Что расширение умеет показывать: название, версию, описание, окно и страницу настроек
pub fn manifest(dir: &str) -> Value {
    let Some(m) = read_json(&Path::new(dir).join("manifest.json")) else { return json!({}) };
    let first = |list: [&Value; 3]| list.into_iter().find_map(Value::as_str).unwrap_or("").to_owned();
    // «__MSG_имя__» — ссылка на перевод
    let locale = m["default_locale"].as_str().filter(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
    let words = ["ru", locale.unwrap_or("en")].map(|l| read_json(&Path::new(dir).join("_locales").join(l).join("messages.json")));
    let translate = |s: String| match s.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) {
        Some(k) => words.iter().flatten().find_map(|w| w.as_object()?.iter().find(|(name, _)| name.eq_ignore_ascii_case(k))?.1["message"].as_str()).unwrap_or("").to_owned(),
        None => s,
    };
    json!({
        "icon": icon(Path::new(dir), &m).unwrap_or_default(),
        "name": translate(m["name"].as_str().unwrap_or("").into()),
        "powers": crate::crx::powers(&m),
        "version": m["version"].as_str().unwrap_or(""),
        "about": translate(m["description"].as_str().unwrap_or("").into()),
        "popup": first([&m["action"]["default_popup"], &m["browser_action"]["default_popup"], &Value::Null]),
        "options": first([&m["options_ui"]["page"], &m["options_page"], &Value::Null]),
    })
}

/// Системное окно выбора папки; `None`, если его закрыли
pub fn pick_folder(owner: HWND, title: &str) -> Option<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        d.SetTitle(&HSTRING::from(title)).ok()?;
        d.Show(Some(owner)).ok()?;
        Some(take_pwstr(d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?))
    }
}

/// Куда сохранить файл; `name` — предложенное имя, `ext` — расширение без точки
pub fn pick_save(owner: HWND, title: &str, name: &str, ext: &str) -> Option<String> {
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT).ok()?;
        d.SetTitle(&HSTRING::from(title)).ok()?;
        d.SetFileName(&HSTRING::from(name)).ok()?;
        d.SetDefaultExtension(&HSTRING::from(ext)).ok()?;
        d.Show(Some(owner)).ok()?;
        Some(take_pwstr(d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments() {
        assert_eq!(strip_comments("{// a\n\"u\":\"http://x/*y\\\"//\"/* z **/}"), "{\n\"u\":\"http://x/*y\\\"//\"}");
    }

    #[test]
    fn extension_icon() {
        let root = std::env::temp_dir().join(format!("violet-icon-{}", std::process::id()));
        let dir = root.join("ext");
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["ext/16.png", "ext/48.png", "ext/128.png", "ext/x.html", "out.png"] {
            std::fs::write(root.join(f), f).unwrap();
        }
        let get = |icons: Value| icon(&dir, &json!({ "icons": icons }));
        let png = |f: &str| Some(format!("data:image/png;base64,{}", base64(f.as_bytes())));
        assert_eq!(get(json!({"128": "128.png", "16": "16.png", "48": "/48.png"})), png("ext/48.png"));
        assert_eq!(get(json!({"16": "16.png"})), png("ext/16.png"));
        // За пределы папки не выходим, лишнее не читаем
        for bad in [json!({"48": "../out.png"}), json!({"48": "x.html"}), json!({"48": "no.png"}), json!({})] {
            assert_eq!(get(bad), None);
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
