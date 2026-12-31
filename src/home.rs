//! Lumi среди браузеров Windows: без этих записей его нельзя выбрать для ссылок. Файл общий с установщиком.
use std::path::Path;

use windows::{
    Win32::{
        System::{Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree}, Registry::*},
        UI::Shell::*,
    },
    core::{HSTRING, Result, w},
};

const KIND: &str = "LumiHTML";

/// `base` — "Software"; проверки пишут в свою ветку
pub fn register(exe: &Path, base: &str) -> Result<()> {
    let exe = exe.display().to_string();
    let (own, app) = (format!("{base}\\Classes\\{KIND}"), format!("{base}\\Clients\\StartMenuInternet\\Lumi"));
    let can = format!("{app}\\Capabilities");
    let icon = format!("{exe},0");
    let mut all = vec![
        (own.clone(), "", "Страница Lumi".to_owned()),
        (own.clone(), "URL Protocol", String::new()),
        (format!("{own}\\DefaultIcon"), "", icon.clone()),
        (format!("{own}\\Application"), "ApplicationName", "Lumi".into()),
        (format!("{own}\\Application"), "ApplicationIcon", icon.clone()),
        (format!("{own}\\shell\\open\\command"), "", format!("\"{exe}\" \"%1\"")),
        (app.clone(), "", "Lumi".into()),
        (format!("{app}\\DefaultIcon"), "", icon.clone()),
        (format!("{app}\\shell\\open\\command"), "", format!("\"{exe}\"")),
        (can.clone(), "ApplicationName", "Lumi".into()),
        (can.clone(), "ApplicationDescription", "Быстрый браузер".into()),
        (can.clone(), "ApplicationIcon", icon),
        (format!("{can}\\StartMenu"), "StartMenuInternet", "Lumi".into()),
    ];
    all.extend(["http", "https"].map(|p| (format!("{can}\\URLAssociations"), p, KIND.to_owned())));
    all.extend([".htm", ".html", ".xhtml", ".pdf", ".svg", ".webp"].map(|p| (format!("{can}\\FileAssociations"), p, KIND.to_owned())));
    all.push((format!("{base}\\RegisteredApplications"), "Lumi", format!("Software\\{}", can.strip_prefix(base).unwrap_or(&can).trim_start_matches('\\'))));
    unsafe {
        for (key, name, value) in all {
            let v = HSTRING::from(value);
            RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() as u32 + 1) * 2).ok()?;
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

#[allow(dead_code)] // нужно только установщику
pub fn unregister(base: &str) {
    unsafe {
        for key in [format!("{base}\\Classes\\{KIND}"), format!("{base}\\Clients\\StartMenuInternet\\Lumi")] {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key));
        }
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("{base}\\RegisteredApplications")), w!("Lumi"));
    }
}

/// Ссылки из программ открывает Lumi
#[allow(dead_code)] // нужно только браузеру
pub fn chosen() -> bool {
    unsafe {
        CoCreateInstance::<_, IApplicationAssociationRegistration>(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER)
            .and_then(|r| r.QueryCurrentDefault(w!("https"), AT_URLPROTOCOL, AL_EFFECTIVE))
            .is_ok_and(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0.cast())); s } == KIND)
    }
}
