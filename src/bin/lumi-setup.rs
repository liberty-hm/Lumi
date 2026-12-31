//! Установка Lumi. Файлы браузера дописаны в конец этой программы (их кладёт `tools/pack.mjs`).
//! Копия без них лежит рядом с браузером как `uninstall.exe` и удаляет его.
#![windows_subsystem = "windows"]

use std::{
    cell::RefCell,
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::*,
        Networking::WinInet::DeleteUrlCacheEntryW,
        Graphics::{Direct2D::Common::*, Direct2D::*, DirectWrite::*, Dwm::*, Dxgi::Common::*, Gdi::*},
        Security::WinTrust::*,
        System::{Com::Urlmon::URLDownloadToFileW, Com::*, LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
        UI::{Controls::{MARGINS, WM_MOUSELEAVE}, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, Result, w},
};
use windows_numerics::Vector2;

#[path = "../home.rs"]
mod home;

type Res<T> = std::result::Result<T, String>;

const MAGIC: &[u8] = b"LUMIPACK";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE: &str = "lumi.exe";
const REMOVER: &str = "uninstall.exe";
const NO_WINDOW: u32 = 0x0800_0000;
const W: f32 = 440.0;
const H: f32 = 330.0;
const SAID: u32 = WM_APP + 1;

/// Проверки ставят браузер в отдельную папку и не показывают окно
fn test() -> Option<PathBuf> {
    if cfg!(debug_assertions) { env::var_os("LUMI_SETUP_TEST").map(PathBuf::from) } else { None }
}

#[derive(Clone)]
struct Places {
    app: PathBuf,
    data: PathBuf,
    links: [PathBuf; 2],
    key: String,
    /// Ветка реестра для записи о браузере
    base: &'static str,
    /// Обновление запустил сам Lumi: ничего не спрашиваем
    update: bool,
}

fn places() -> Places {
    let known = |id| unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map(|p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0.cast()));
            PathBuf::from(s)
        })
    };
    let (local, menu, desk, key) = match test() {
        Some(t) => (t.join("Local"), t.join("Menu"), t.join("Desktop"), "Software\\LumiSetupTest"),
        None => (
            known(&FOLDERID_LocalAppData).unwrap_or_default(),
            known(&FOLDERID_Programs).unwrap_or_default(),
            known(&FOLDERID_Desktop).unwrap_or_default(),
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Lumi",
        ),
    };
    // Так же папку данных выбирает и сам браузер
    let old = local.join("Violet");
    let data = if old.join("violet.db").exists() { old } else { local.join("Lumi") };
    Places { app: local.join("Programs").join("Lumi"), data, links: [menu.join("Lumi.lnk"), desk.join("Lumi.lnk")], key: key.into(), base: if test().is_some() { "Software\\LumiSetupTestWeb" } else { "Software" }, update: env::args().nth(1).as_deref() == Some("--update") }
}

// ---- Файлы внутри установщика

struct Pack {
    own: Vec<u8>,
    files: Vec<(String, Vec<u8>)>,
}

/// Конец файла: содержимое, список «имя, размер», длина списка, метка
fn unpack(all: &[u8]) -> Option<Pack> {
    let rest = all.strip_suffix(MAGIC)?;
    let (rest, n) = rest.split_last_chunk::<4>()?;
    let (mut rest, list) = rest.split_at_checked(rest.len().checked_sub(u32::from_le_bytes(*n) as usize)?)?;
    let mut files = vec![];
    for line in std::str::from_utf8(list).ok()?.lines().rev() {
        let (name, size) = line.split_once('\t')?;
        if name.contains(['/', '\\', ':']) || name.starts_with('.') {
            return None;
        }
        let (head, data) = rest.split_at_checked(rest.len().checked_sub(size.parse().ok()?)?)?;
        files.push((name.to_owned(), data.to_vec()));
        rest = head;
    }
    Some(Pack { own: rest.to_vec(), files })
}

// ---- Работа

fn say<T, E: std::fmt::Display>(r: std::result::Result<T, E>, what: &str) -> Res<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

/// Подмена целиком: недописанный файл на место рабочего не попадёт
fn put(to: &Path, data: &[u8]) -> Res<()> {
    let new = to.with_extension("new");
    let what = format!("Не записался {}", to.file_name().unwrap_or_default().display());
    say(fs::write(&new, data), &what)?;
    say(fs::rename(&new, to), &what)
}

/// Окна Lumi, запущенного из этой папки. Чужие копии не трогаем
fn running(app: &Path) -> Vec<(HWND, u32)> {
    let (mut found, mut last) = (vec![], None);
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, w!("VioletMain"), PCWSTR::null()) {
            last = Some(h);
            let mut id = 0;
            GetWindowThreadProcessId(h, Some(&mut id));
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) {
                let (mut name, mut n) = ([0u16; 1024], 1024);
                if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut n).is_ok() {
                    let path = String::from_utf16_lossy(&name[..n as usize]).to_lowercase();
                    if path == app.join(EXE).to_string_lossy().to_lowercase() {
                        found.push((h, id));
                    }
                }
                let _ = CloseHandle(p);
            }
        }
    }
    found
}

fn stop(app: &Path) -> Res<()> {
    for (h, id) in running(app) {
        unsafe {
            let p = say(OpenProcess(PROCESS_SYNCHRONIZE, false, id), "Lumi не отвечает")?;
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            let gone = WaitForSingleObject(p, 10_000) == WAIT_OBJECT_0;
            let _ = CloseHandle(p);
            if !gone {
                return Err("Lumi не закрылся. Закрой его и попробуй снова".into());
            }
        }
    }
    Ok(())
}

fn read_reg(root: HKEY, key: &str, name: &str) -> String {
    let (mut data, mut size) = ([0u16; 256], 512u32);
    let r = unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(data.as_mut_ptr().cast()), Some(&mut size)) };
    if r.is_err() { String::new() } else { String::from_utf16_lossy(&data[..(size as usize / 2).saturating_sub(1)]) }
}

/// Стоит ли движок WebView2; в Windows 11 он есть всегда
fn engine() -> bool {
    if test().is_some() && env::var_os("LUMI_SETUP_BARE").is_some() {
        return false;
    }
    let id = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    [
        (HKEY_LOCAL_MACHINE, format!("SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{id}")),
        (HKEY_CURRENT_USER, format!("Software\\Microsoft\\EdgeUpdate\\Clients\\{id}")),
    ]
    .iter()
    .any(|(root, key)| !matches!(read_reg(*root, key, "pv").as_str(), "" | "0.0.0.0"))
}

/// Подпись файла проверяет сама Windows
fn signed(file: &Path) -> bool {
    let path = HSTRING::from(file);
    let mut info = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(path.as_ptr()), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_IGNORE,
        ..Default::default()
    };
    let mut kind = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe { WinVerifyTrust(HWND(INVALID_HANDLE_VALUE.0), &mut kind, (&raw mut data).cast()) == 0 }
}

fn add_engine() -> Res<()> {
    let real = "https://go.microsoft.com/fwlink/p/?LinkId=2124703".to_owned();
    let url = if test().is_some() { env::var("LUMI_SETUP_BARE").unwrap_or(real) } else { real };
    let dir = env::temp_dir().join(format!("lumi-setup-{}", std::process::id()));
    say(fs::create_dir_all(&dir), "Нет места для загрузки")?;
    let file = dir.join("MicrosoftEdgeWebview2Setup.exe");
    let done = (|| {
        // Иначе после оборванной загрузки Windows снова отдала бы тот же файл из своего кэша
        let _ = unsafe { DeleteUrlCacheEntryW(&HSTRING::from(&url)) };
        unsafe { URLDownloadToFileW(None, &HSTRING::from(&url), &HSTRING::from(file.as_path()), 0, None) }.map_err(|_| "WebView2 не скачался. Проверь интернет и попробуй снова")?;
        if !signed(&file) {
            return Err("WebView2 скачался повреждённым. Попробуй снова".to_owned());
        }
        if test().is_some() {
            return Ok(());
        }
        let _ = say(Command::new(&file).args(["/silent", "/install"]).status(), "WebView2 не запустился")?;
        if engine() { Ok(()) } else { Err("WebView2 не установился. Попробуй снова".into()) }
    })();
    let _ = fs::remove_file(&file);
    let _ = fs::remove_dir(&dir);
    done
}

fn link(at: &Path, app: &Path) -> Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(app.join(EXE).as_path()))?;
        l.SetWorkingDirectory(&HSTRING::from(app))?;
        l.SetDescription(w!("Браузер Lumi"))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

fn install(pack: &Pack, p: &Places, desk: bool, tell: &dyn Fn(&str)) -> Res<()> {
    if !engine() {
        tell("Скачиваю WebView2 от Microsoft");
        add_engine()?;
    }
    tell("Устанавливаю");
    stop(&p.app)?;
    say(fs::create_dir_all(&p.app), "Не создалась папка")?;
    for (name, data) in &pack.files {
        put(&p.app.join(name), data)?;
    }
    put(&p.app.join(REMOVER), &pack.own)?;
    for (at, on) in p.links.iter().zip([true, desk]) {
        if on {
            if let Some(dir) = at.parent() {
                let _ = fs::create_dir_all(dir);
            }
            say(link(at, &p.app), "Не создался ярлык")?;
        } else {
            let _ = fs::remove_file(at);
        }
    }
    let (key, exe) = (HSTRING::from(&p.key), p.app.join(EXE));
    let _ = home::register(&exe, p.base);
    let size: usize = pack.files.iter().map(|f| f.1.len()).sum::<usize>() + pack.own.len();
    let texts = [
        ("DisplayName", "Lumi".to_owned()),
        ("DisplayVersion", VERSION.to_owned()),
        ("Publisher", "Lumi".to_owned()),
        ("DisplayIcon", exe.display().to_string()),
        ("InstallLocation", p.app.display().to_string()),
        ("UninstallString", format!("\"{}\"", p.app.join(REMOVER).display())),
    ];
    unsafe {
        for (name, value) in texts {
            let v = HSTRING::from(value);
            say(RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() as u32 + 1) * 2).ok(), "Windows не записала программу в список")?;
        }
        for (name, value) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", size as u32 / 1024)] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_DWORD.0, Some((&raw const value).cast()), 4);
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

fn remove(pack: &[&str], p: &Places, data: bool, tell: &dyn Fn(&str)) -> Res<()> {
    tell("Удаляю");
    stop(&p.app)?;
    // Движок отпускает файлы не сразу
    let patient = |f: &dyn Fn() -> std::io::Result<()>| {
        let since = Instant::now();
        loop {
            match f() {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound && since.elapsed() < Duration::from_secs(8) => std::thread::sleep(Duration::from_millis(200)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                r => return r,
            }
        }
    };
    for name in pack {
        say(patient(&|| fs::remove_file(p.app.join(name))), "Не удалился файл браузера")?;
    }
    if data {
        say(patient(&|| fs::remove_dir_all(&p.data)), "Не удалились данные")?;
    }
    for at in &p.links {
        let _ = fs::remove_file(at);
    }
    unsafe {
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(&p.key));
        home::unregister(p.base);
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

/// Работающая программа не может удалить свой файл, это делает команда вслед за ней. Папка удалится, только если пуста
fn bury(app: &Path) {
    let me = app.join(REMOVER);
    let line = format!("/d /c for /l %i in (1,1,20) do @(ping -n 2 127.0.0.1 >nul & del /q \"{0}\" 2>nul & if not exist \"{0}\" (rd \"{1}\" 2>nul & exit))", me.display(), app.display());
    let _ = Command::new("cmd.exe").raw_arg(line).current_dir(env::temp_dir()).creation_flags(NO_WINDOW).spawn();
}

/// Что лежит в папке браузера кроме самого `uninstall.exe`
const OURS: [&str; 3] = [EXE, "WebView2Loader.dll", "Лицензии.txt"];

// ---- Окно

#[derive(Clone, PartialEq)]
enum Step {
    Ask,
    Work(String),
    Done,
    Fail(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Spot {
    None,
    Close,
    Toggle,
    Main,
}

struct Ui {
    hwnd: HWND,
    pack: Option<std::sync::Arc<Pack>>,
    places: Places,
    busy: bool,
    fresh: bool,
    bare: bool,
    step: Step,
    next: Option<Step>,
    since: Instant,
    on: bool,
    knob: f32,
    over: Spot,
    glow: [f32; 3],
    last: Instant,
    ticking: bool,
    d2d: ID2D1Factory,
    target: Option<(ID2D1DCRenderTarget, Option<ID2D1Bitmap>)>,
    fonts: [IDWriteTextFormat; 4],
}

thread_local!(static UI: RefCell<Option<Ui>> = const { RefCell::new(None) });

fn rect(l: f32, t: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }
}

const CLOSE: D2D_RECT_F = D2D_RECT_F { left: W - 44.0, top: 12.0, right: W - 12.0, bottom: 44.0 };
const TOGGLE: D2D_RECT_F = D2D_RECT_F { left: 60.0, top: 196.0, right: W - 60.0, bottom: 232.0 };
const MAIN: D2D_RECT_F = D2D_RECT_F { left: 60.0, top: 256.0, right: W - 60.0, bottom: 300.0 };

fn rgb(c: u32, a: f32) -> D2D1_COLOR_F {
    let f = |s: u32| (c >> s & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a }
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

impl Ui {
    fn new(hwnd: HWND, pack: Option<Pack>, places: Places) -> Result<Ui> {
        unsafe {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font = |size, weight, middle: bool| -> Result<IDWriteTextFormat> {
                let f = write.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("ru"))?;
                if middle {
                    f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                }
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(f)
            };
            let fonts = [
                font(28.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, true)?,
                font(14.0, DWRITE_FONT_WEIGHT_NORMAL, true)?,
                font(14.0, DWRITE_FONT_WEIGHT_NORMAL, false)?,
                font(15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, true)?,
            ];
            // Удалённый ярлык обновление не возвращает
            let on = pack.is_some() && (!places.update || places.links[1].exists());
            Ok(Ui {
                hwnd,
                busy: !running(&places.app).is_empty(),
                fresh: !places.app.join(EXE).exists(),
                bare: pack.is_some() && !engine(),
                pack: pack.map(Into::into),
                places,
                step: Step::Ask,
                next: None,
                since: Instant::now(),
                on,
                knob: if on { 1.0 } else { 0.0 },
                over: Spot::None,
                glow: [0.0; 3],
                last: Instant::now(),
                ticking: false,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                target: None,
                fonts,
            })
        }
    }

    fn wake(&mut self) {
        if !self.ticking {
            self.ticking = true;
            self.last = Instant::now();
            unsafe { SetTimer(Some(self.hwnd), 1, 10, None) };
        }
    }

    /// Прежнее уходит, новое появляется каскадом
    fn go(&mut self, to: Step) {
        self.next = Some(to);
        self.since = Instant::now();
        self.wake();
    }

    fn tick(&mut self) {
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        let near = |v: &mut f32, to: f32| {
            *v += (to - *v) * (1.0 - (-dt * 16.0).exp());
            if (*v - to).abs() < 0.004 {
                *v = to;
            }
            *v == to
        };
        let mut calm = near(&mut self.knob, if self.on { 1.0 } else { 0.0 });
        for (g, spot) in self.glow.iter_mut().zip([Spot::Close, Spot::Toggle, Spot::Main]) {
            calm &= near(g, if self.over == spot { 1.0 } else { 0.0 });
        }
        if self.next.is_some() && self.since.elapsed().as_millis() > 150 {
            self.step = self.next.take().unwrap();
            self.since = Instant::now();
        }
        let still = self.next.is_none() && self.since.elapsed().as_millis() > 800 && !matches!(self.step, Step::Work(_));
        if calm && still {
            self.ticking = false;
            let _ = unsafe { KillTimer(Some(self.hwnd), 1) };
        }
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    fn words(&self) -> (String, String, Option<&'static str>, Option<&'static str>) {
        let setup = self.pack.is_some();
        match (&self.step, setup) {
            (Step::Ask, true) => {
                let sub = if self.bare {
                    "Нужен интернет: вместе с Lumi\nскачается WebView2 от Microsoft"
                } else if self.busy {
                    "Lumi сейчас открыт, он закроется.\nЗакладки и настройки останутся"
                } else if !self.fresh {
                    "Закладки и настройки останутся"
                } else {
                    "Быстрый браузер без рекламы"
                };
                ("Lumi".into(), sub.into(), Some("Ярлык на рабочем столе"), Some(if self.fresh { "Установить" } else { "Обновить" }))
            }
            (Step::Ask, false) => {
                let sub = if self.busy { "Он сейчас открыт и закроется" } else { "Браузер исчезнет с этого компьютера" };
                ("Удалить Lumi?".into(), sub.into(), Some("Удалить закладки, коды и настройки"), Some("Удалить"))
            }
            (Step::Work(what), _) => ("Lumi".into(), what.clone(), None, None),
            (Step::Done, true) => ("Готово".into(), "Lumi есть в меню «Пуск»".into(), None, Some("Открыть Lumi")),
            (Step::Done, false) => ("Lumi удалён".into(), String::new(), None, Some("Закрыть")),
            (Step::Fail(why), _) => ("Не получилось".into(), why.clone(), None, Some("Повторить")),
        }
    }

    /// Значок самой программы в виде картинки
    fn logo(rt: &ID2D1DCRenderTarget) -> Result<ID2D1Bitmap> {
        unsafe {
            let icon = HICON(LoadImageW(Some(GetModuleHandleW(None)?.into()), PCWSTR(1 as _), IMAGE_ICON, 256, 256, LR_DEFAULTCOLOR)?.0);
            let mut i = ICONINFO::default();
            GetIconInfo(icon, &mut i)?;
            let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: 256, biHeight: -256, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut px = vec![0u8; 256 * 256 * 4];
            let dc = GetDC(None);
            GetDIBits(dc, i.hbmColor, 0, 256, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            let _ = (DeleteObject(i.hbmColor.into()), DeleteObject(i.hbmMask.into()), DestroyIcon(icon));
            for p in px.chunks_exact_mut(4) {
                for c in 0..3 {
                    p[c] = (p[c] as u32 * p[3] as u32 / 255) as u8;
                }
            }
            let format = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
            rt.CreateBitmap(D2D_SIZE_U { width: 256, height: 256 }, Some(px.as_ptr().cast()), 1024, &format)
        }
    }

    fn paint(&mut self, dc: HDC) -> Result<()> {
        unsafe {
            if self.target.is_none() {
                let props = D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, ..Default::default() };
                let rt = self.d2d.CreateDCRenderTarget(&props)?;
                let dpi = GetDpiForWindow(self.hwnd) as f32;
                rt.SetDpi(dpi, dpi);
                let logo = Self::logo(&rt).ok();
                self.target = Some((rt, logo));
            }
            let (rt, logo) = self.target.as_ref().unwrap();
            let mut size = RECT::default();
            GetClientRect(self.hwnd, &mut size)?;
            rt.BindDC(dc, &size)?;
            let t = self.since.elapsed().as_secs_f32() * 1000.0;
            let leaving = self.next.is_some();
            // Непрозрачность и сдвиг строки каскада
            let row = |i: f32| if leaving { (1.0 - ease(t / 140.0), 0.0) } else { let k = ease((t - i * 70.0) / 380.0); (k, (1.0 - k) * 14.0) };
            let fill = |c: u32, a: f32| rt.CreateSolidColorBrush(&rgb(c, a), None);
            let round = |r: D2D_RECT_F, k: f32| D2D1_ROUNDED_RECT { rect: r, radiusX: k, radiusY: k };
            let text = |s: &str, f: usize, r: D2D_RECT_F, c: u32, a: f32| -> Result<()> {
                let s: Vec<u16> = s.encode_utf16().collect();
                rt.DrawText(&s, &self.fonts[f], &r, &fill(c, a)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                Ok(())
            };
            rt.BeginDraw();
            let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: rgb(0x2B2054, 1.0) }, D2D1_GRADIENT_STOP { position: 1.0, color: rgb(0x120E24, 1.0) }];
            let stops = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: 0.0, Y: 0.0 }, endPoint: Vector2 { X: W * 0.4, Y: H } };
            rt.FillRectangle(&rect(0.0, 0.0, W, H), &rt.CreateLinearGradientBrush(&line, None, &stops)?);

            let working = matches!(self.step, Step::Work(_));
            if !working {
                rt.FillRoundedRectangle(&round(CLOSE, 10.0), &fill(0xFFFFFF, 0.10 * self.glow[0])?);
                let (x, y, b) = (W - 28.0, 28.0, fill(0xFFFFFF, 0.55 + 0.45 * self.glow[0])?);
                for s in [-4.5f32, 4.5] {
                    rt.DrawLine(Vector2 { X: x - 4.5, Y: y - s }, Vector2 { X: x + 4.5, Y: y + s }, &b, 1.3, None);
                }
            }
            if let Some(b) = logo {
                rt.DrawBitmap(b, Some(&rect(W / 2.0 - 32.0, 32.0, 64.0, 64.0)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }
            let (title, sub, toggle, main) = self.words();
            let (a, y) = row(0.0);
            text(&title, 0, rect(20.0, 102.0 + y, W - 40.0, 40.0), 0xFFFFFF, a)?;
            let (a, y) = row(1.0);
            text(&sub, 1, rect(24.0, 142.0 + y, W - 48.0, 44.0), 0xFFFFFF, 0.62 * a)?;
            if let Some(label) = toggle {
                let (a, y) = row(2.0);
                text(label, 2, rect(TOGGLE.left + 4.0, TOGGLE.top + y, 270.0, 36.0), 0xFFFFFF, (0.82 + 0.18 * self.glow[1]) * a)?;
                let (x, y) = (TOGGLE.right - 42.0, TOGGLE.top + 8.0 + y);
                rt.FillRoundedRectangle(&round(rect(x, y, 38.0, 20.0), 10.0), &fill(0xFFFFFF, 0.16 * (1.0 - self.knob) * a)?);
                rt.FillRoundedRectangle(&round(rect(x, y, 38.0, 20.0), 10.0), &fill(0x8B7BFF, self.knob * a)?);
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x + 10.0 + 18.0 * self.knob, Y: y + 10.0 }, radiusX: 7.0, radiusY: 7.0 }, &fill(0xFFFFFF, a)?);
            }
            if let Some(label) = main {
                let (a, y) = row(3.0);
                let r = D2D_RECT_F { top: MAIN.top + y, bottom: MAIN.bottom + y, ..MAIN };
                rt.FillRoundedRectangle(&round(r, 14.0), &fill(0x7C6BF5, a)?);
                rt.FillRoundedRectangle(&round(r, 14.0), &fill(0xFFFFFF, 0.12 * self.glow[2] * a)?);
                text(label, 3, r, 0xFFFFFF, a)?;
            }
            if working {
                let (a, _) = row(2.0);
                for i in 0..3 {
                    let wave = ((t / 1000.0 * 1.3 - i as f32 * 0.18) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                    let r = 3.6 + 1.6 * wave;
                    rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: W / 2.0 + (i as f32 - 1.0) * 18.0, Y: 226.0 }, radiusX: r, radiusY: r }, &fill(0xA99CFF, (0.35 + 0.65 * wave) * a)?);
                }
            }
            if rt.EndDraw(None, None).is_err() {
                self.target = None;
            }
            Ok(())
        }
    }

    fn spot(&self, x: f32, y: f32) -> Spot {
        let inside = |r: &D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        let (_, _, toggle, main) = self.words();
        match () {
            _ if self.next.is_some() || matches!(self.step, Step::Work(_)) => Spot::None,
            _ if inside(&CLOSE) => Spot::Close,
            _ if toggle.is_some() && inside(&TOGGLE) => Spot::Toggle,
            _ if main.is_some() && inside(&MAIN) => Spot::Main,
            _ => Spot::None,
        }
    }

    /// Нажатие. `true` — пора закрываться
    fn press(&mut self, spot: Spot) -> bool {
        match spot {
            Spot::None => {}
            Spot::Close => return true,
            Spot::Toggle => {
                self.on = !self.on;
                self.wake();
            }
            Spot::Main if self.step == Step::Done => {
                if self.pack.is_some() && test().is_none() {
                    let mut lumi = Command::new(self.places.app.join(EXE));
                    if self.places.update {
                        lumi.arg("--again");
                    }
                    let _ = lumi.current_dir(&self.places.app).spawn();
                }
                return true;
            }
            Spot::Main => {
                self.over = Spot::None;
                self.go(Step::Work(if self.pack.is_some() { "Готовлю" } else { "Удаляю" }.into()));
                let (pack, places, on, to) = (self.pack.clone(), self.places.clone(), self.on, self.hwnd.0 as usize);
                std::thread::spawn(move || {
                    let send = |s: Step| unsafe {
                        let _ = PostMessageW(Some(HWND(to as _)), SAID, WPARAM(0), LPARAM(Box::into_raw(Box::new(s)) as isize));
                    };
                    let began = Instant::now();
                    let r = work(pack.as_deref(), &places, on, &|s| send(Step::Work(s.into())));
                    // Слишком короткая работа мелькнула бы
                    std::thread::sleep(Duration::from_millis(900).saturating_sub(began.elapsed()));
                    send(match r {
                        Ok(()) => Step::Done,
                        Err(e) => Step::Fail(e),
                    });
                });
            }
        }
        false
    }
}

fn work(pack: Option<&Pack>, places: &Places, on: bool, tell: &dyn Fn(&str)) -> Res<()> {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    match pack {
        Some(p) => install(p, places, on, tell),
        None => remove(&OURS, places, on, tell),
    }
}

/// Обращение к окну. Вложенные сообщения во время работы с ним пропускаем
fn with<T: Default>(f: impl FnOnce(&mut Ui) -> T) -> T {
    UI.with(|u| u.try_borrow_mut().ok().and_then(|mut u| u.as_mut().map(f)).unwrap_or_default())
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = |l: LPARAM| {
        let k = unsafe { GetDpiForWindow(h) } as f32 / 96.0;
        ((l.0 & 0xFFFF) as i16 as f32 / k, (l.0 >> 16 & 0xFFFF) as i16 as f32 / k)
    };
    unsafe {
        let shut = match m {
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                with(|u| u.paint(dc).ok());
                let _ = EndPaint(h, &p);
                false
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_TIMER => {
                with(Ui::tick);
                false
            }
            SAID => {
                let s = Box::from_raw(lp.0 as *mut Step);
                with(|u| {
                    // Меняется только подпись: уходить и приходить незачем
                    match (&mut u.next, &mut u.step, *s) {
                        (Some(Step::Work(old)), _, Step::Work(new)) | (None, Step::Work(old), Step::Work(new)) => *old = new,
                        (_, _, s) => u.go(s),
                    }
                    // После обновления Lumi открывается сам
                    if u.places.update && u.next == Some(Step::Done) {
                        (u.step, u.next) = (Step::Done, None);
                        u.press(Spot::Main)
                    } else {
                        false
                    }
                })
            }
            WM_NCHITTEST => {
                let mut p = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: (lp.0 >> 16 & 0xFFFF) as i16 as i32 };
                let _ = ScreenToClient(h, &mut p);
                let (x, y) = at(LPARAM(((p.y as u16 as isize) << 16) | p.x as u16 as isize));
                let hit = with(|u| u.spot(x, y) != Spot::None);
                return LRESULT(if hit { HTCLIENT } else { HTCAPTION } as isize);
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_NCMOUSEMOVE => {
                let (x, y) = at(lp);
                with(|u| {
                    let now = if m == WM_MOUSEMOVE { u.spot(x, y) } else { Spot::None };
                    if now != u.over {
                        u.over = now;
                        u.wake();
                    }
                });
                if m == WM_MOUSEMOVE {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                false
            }
            WM_LBUTTONUP => {
                let (x, y) = at(lp);
                with(|u| {
                    let s = u.spot(x, y);
                    u.press(s)
                })
            }
            WM_KEYDOWN => with(|u| {
                let free = u.next.is_none() && !matches!(u.step, Step::Work(_));
                match VIRTUAL_KEY(wp.0 as u16) {
                    VK_RETURN if free => u.press(Spot::Main),
                    VK_SPACE if free && u.step == Step::Ask => u.press(Spot::Toggle),
                    VK_ESCAPE => free,
                    _ => false,
                }
            }),
            // Посреди работы не закрываемся
            WM_CLOSE => with(|u| u.next.is_none() && !matches!(u.step, Step::Work(_))),
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                with(|u| u.target = None);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = InvalidateRect(Some(h), None, false);
                false
            }
            WM_DESTROY => {
                // Рисование освобождаем здесь, а не при выходе из программы. Итог уходит кодом завершения
                let done = UI.with(|u| u.borrow_mut().take()).is_some_and(|u| u.step == Step::Done);
                PostQuitMessage(done as i32);
                false
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        };
        if shut {
            let _ = DestroyWindow(h);
        }
    }
    LRESULT(0)
}

fn window(pack: Option<Pack>, places: Places) -> Result<bool> {
    unsafe {
        let own: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = |n| LoadImageW(Some(own), PCWSTR(1 as _), IMAGE_ICON, n, n, LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: own, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon(GetSystemMetrics(SM_CXICON)), lpszClassName: w!("LumiSetup"), ..Default::default() };
        RegisterClassW(&class);
        let dpi = GetDpiForSystem();
        let (w, h) = ((W * dpi as f32 / 96.0) as i32, (H * dpi as f32 / 96.0) as i32);
        let hidden = test().is_some();
        let (x, y) = if hidden { (-8000, 0) } else { ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2) };
        let title = if pack.is_some() { w!("Установка Lumi") } else { w!("Удаление Lumi") };
        let hwnd = CreateWindowExW(if hidden { WS_EX_NOACTIVATE } else { WINDOW_EX_STYLE(0) }, w!("LumiSetup"), title, WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX, x, y, w, h, None, None, Some(own), None)?;
        SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon(GetSystemMetrics(SM_CXSMICON)).0 as isize)));
        let corner = 2i32;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), 4);
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyBottomHeight: 1, ..Default::default() });
        let mut ui = Ui::new(hwnd, pack, places)?;
        ui.wake();
        if ui.places.update && ui.pack.is_some() {
            ui.press(Spot::Main);
        }
        UI.with(|u| *u.borrow_mut() = Some(ui));
        // Окно невидимо, пока не нарисован первый кадр: иначе мигнуло бы чёрным
        let cloak = |on: i32| DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&raw const on).cast(), 4);
        let _ = cloak(1);
        let _ = ShowWindow(hwnd, if hidden { SW_SHOWNOACTIVATE } else { SW_SHOW });
        let _ = UpdateWindow(hwnd);
        let _ = cloak(0);
        if !hidden {
            let _ = SetForegroundWindow(hwnd);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Ok(m.wParam.0 == 1)
    }
}

fn main() {
    let _ = unsafe { (CoInitializeEx(None, COINIT_APARTMENTTHREADED), SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)) };
    let fatal = |s: &str| -> ! {
        unsafe { MessageBoxW(None, &HSTRING::from(s), w!("Lumi"), MB_ICONERROR) };
        std::process::exit(1)
    };
    let me = env::current_exe().unwrap_or_default();
    let mut places = places();
    let pack = fs::read(&me).ok().and_then(|d| unpack(&d));
    let removing = pack.is_none();
    if removing {
        // Без файлов внутри это либо удаление, либо оборванная загрузка
        let dir = me.parent().unwrap_or(Path::new("")).to_owned();
        if me.file_name().is_none_or(|n| !n.eq_ignore_ascii_case(REMOVER)) || !dir.join(EXE).exists() {
            fatal("Файл установки скачался не полностью. Скачай его ещё раз.");
        }
        places.app = dir;
    }
    let app = places.app.clone();
    match window(pack, places) {
        Ok(true) if removing => bury(&app),
        Ok(_) => {}
        Err(e) => fatal(&format!("Не удалось открыть окно установки: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs() {
        let mut all = b"MZ own".to_vec();
        all.extend(b"onetwo2");
        let list = "a.exe\t3\nb.txt\t4\n";
        all.extend(list.as_bytes());
        all.extend((list.len() as u32).to_le_bytes());
        all.extend(MAGIC);
        let p = unpack(&all).unwrap();
        assert_eq!(p.own, b"MZ own");
        assert_eq!(p.files, [("b.txt".to_owned(), b"two2".to_vec()), ("a.exe".to_owned(), b"one".to_vec())]);
        // Оборванная загрузка и имя, ведущее из папки
        assert!(unpack(&all[..all.len() - 1]).is_none());
        let bad = [b"xx".as_slice(), b"..\\a\t2\n", &7u32.to_le_bytes(), MAGIC].concat();
        assert!(unpack(&bad).is_none());
    }
}
