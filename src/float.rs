//! Окошки, которые движок открывает сам: видео поверх остальных окон. Для Windows это окна WebView2,
//! поэтому значок и имя Lumi на панели задач ставим им мы.
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM},
        System::{Com::StructuredStorage::PROPVARIANT, LibraryLoader::GetModuleHandleW},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::*,
        },
    },
    core::{GUID, PCWSTR, Result},
};

/// Следит за окнами движка: `engine` — номер его главного процесса
pub fn watch(engine: u32) {
    unsafe { SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, None, Some(seen), engine, 0, WINEVENT_OUTOFCONTEXT) };
}

unsafe extern "system" fn seen(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 || event == EVENT_OBJECT_DESTROY {
        return;
    }
    unsafe {
        let mut name = [0u16; 32];
        let n = GetClassNameW(window, &mut name) as usize;
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        // Подсказки и прочие мелочи движка на панель задач не попадают, страницы лежат внутри окна Lumi
        if GetAncestor(window, GA_ROOT) != window || String::from_utf16_lossy(&name[..n]) != "Chrome_WidgetWin_1" || style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0 {
            return;
        }
        for (kind, w, h) in [(ICON_BIG, SM_CXICON, SM_CYICON), (ICON_SMALL, SM_CXSMICON, SM_CYSMICON)] {
            let module = GetModuleHandleW(None).unwrap_or_default();
            if let Ok(icon) = LoadImageW(Some(module.into()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(w), GetSystemMetrics(h), LR_SHARED) {
                SendMessageTimeoutW(window, WM_SETICON, WPARAM(kind as usize), LPARAM(icon.0 as isize), SMTO_ABORTIFHUNG, 200, None);
            }
        }
        let _ = sign(window);
        #[cfg(debug_assertions)]
        if std::env::var_os("VIOLET_BACKGROUND").is_some() {
            let _ = SetWindowPos(window, None, -8000, 0, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// Без своего имени панель задач берёт значок из файла движка, что бы ни стояло у самого окна
unsafe fn sign(window: HWND) -> Result<()> {
    let me = std::env::current_exe().unwrap_or_default().display().to_string();
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(window)? };
    // Имя программы (5) ставится последним: по нему Windows перечитывает остальное
    for (pid, value) in [(2, format!("\"{me}\"")), (3, format!("{me},0")), (4, "Lumi".into()), (5, "Lumi.Video".into())] {
        let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid };
        unsafe { store.SetValue(&key, &PROPVARIANT::from(value.as_str()))? };
    }
    unsafe { store.Commit() }
}
