#![windows_subsystem = "windows"]

mod ads;
mod asks;
mod app;
mod bubble;
mod crx;
mod dark;
mod down;
mod find;
mod float;
mod fly;
mod home;
mod input;
mod otp;
mod pass;
mod profile;
mod rim;
mod settings;
mod skip;
mod sound;
mod store;
mod tasks;
mod tools;
mod translate;
mod update;
mod webview;

use std::{env, path::PathBuf, time::Duration};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            Threading::CreateMutexW,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, PCWSTR, w},
};

pub fn fatal(message: &str) -> ! {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("Lumi"), MB_ICONERROR) };
    std::process::exit(1)
}

pub fn warn(message: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("Lumi"), MB_ICONWARNING) };
}

fn main() {
    // Проверка второго запуска: ссылку получает указанное окно
    #[cfg(debug_assertions)]
    if let (Some(to), Some(link)) = (env::var("VIOLET_SEND_TO").ok().and_then(|s| s.parse::<isize>().ok()), env::args().nth(1)) {
        return app::pass(windows::Win32::Foundation::HWND(to as _), &link);
    }
    let custom = env::var_os("VIOLET_DATA").map(PathBuf::from);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Имена окна и мьютекса прежние: старая сборка и новая не должны открыть одни данные вместе.
        // Второй запуск просто показывает уже открытое окно. Мьютекс живёт до конца процесса.
        if custom.is_none() {
            let taken = || match CreateMutexW(None, false, w!("VioletBrowser")) {
                Ok(m) if GetLastError() == ERROR_ALREADY_EXISTS => CloseHandle(m).is_ok(),
                _ => false,
            };
            // После падения движка прежний Lumi ещё закрывается
            let patience = if env::args().nth(1).as_deref() == Some(app::AGAIN) { 100 } else { 0 };
            let mut busy = taken();
            for _ in 0..patience {
                if !busy {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
                busy = taken();
            }
            if busy {
                if let Ok(h) = FindWindowW(app::CLASS_W, PCWSTR::null()) {
                    if IsIconic(h).as_bool() {
                        let _ = ShowWindow(h, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(h);
                    // Программа просит открыть ссылку: её откроет уже запущенный Lumi
                    if let Some(link) = env::args().nth(1) {
                        app::pass(h, &link);
                    }
                }
                return;
            }
        }
    }
    let dir = custom.unwrap_or_else(|| {
        let root = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default());
        // Раньше браузер назывался Violet. Папку не переносим: расширения привязаны к полному пути
        let old = root.join("Violet");
        if old.join("violet.db").exists() { old } else { root.join("Lumi") }
    });
    if let Err(e) = std::fs::create_dir_all(&dir) {
        fatal(&format!("Не удалось создать папку данных {}: {e}", dir.display()));
    }
    app::run(dir)
}
