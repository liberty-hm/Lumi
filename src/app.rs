//! Окно, вкладки и вся логика браузера.
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopWindowTarget},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    window::{Fullscreen, Icon, ResizeDirection, Window, WindowBuilder},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, TrySuspendCompletedHandler};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DWMWINDOWATTRIBUTE, DwmEnableBlurBehindWindow, DwmSetWindowAttribute},
            Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint, CombineRgn, CreateRectRgn, CreateRoundRectRgn, CreateSolidBrush, DCX_CACHE, DeleteObject, FillRect, GetDCEx, RGN_DIFF, ReleaseDC, ScreenToClient, SetWindowRgn},
        },
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Interface, PCWSTR, w},
};

use crate::{
    ads::{Ads, same_site, welcome},
    asks::{self, Answer, Ask},
    bubble::{self, Over, Say},
    crx::{self, Pack},
    dark::{self, Styles},
    down::{self, Downs},
    find, float, home, skip::{self, Skips}, sound, translate, update,
    fatal, input, warn,
    otp::{self, Otp},
    pass::{Offer, Passes, Typed},
    profile::{self, Extension},
    rim::{self, Rim},
    settings::Settings,
    store::{SavedTab, Store},
    fly::Fly,
    tasks::{self, Meter},
    tools::{self, Link, What},
    webview::{self, Bus, Ev, Popup, Shortcut, flag, text},
};

/// Запуск после падения движка: дождаться, пока прежний Lumi уйдёт, и вернуть все вкладки
pub const AGAIN: &str = "--again";
pub const CLASS: &str = "VioletMain";
pub const CLASS_W: PCWSTR = w!("VioletMain");
const HOST_CLASS: PCWSTR = w!("VioletPage");
/// Без кисти и с WS_EX_TRANSPARENT: сквозь прозрачные углы всплывающего окна виден сайт, а не подложка главного окна
const BUBBLE_CLASS: PCWSTR = w!("VioletBubble");
const SHELL_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/shell.html"));

// Те же размеры заданы в ui/shell.css
const TOP: f64 = 44.0;
/// Панель закладок под полосой вкладок
const BAR: f64 = 32.0;
/// Две страницы рядом: зазор между ними и место под полоску над открытой. Те же числа в ui/pair.ts
const GAP: f64 = 8.0;
const MARK: f64 = 3.0;
/// Сколько доигрывает уход содержимого; совпадает с GONE в motion.ts
/// Сколько ждать ответа страницы о недописанном: зависшая не должна мешать себя закрыть
const DRAFT_WAIT: Duration = Duration::from_millis(500);
const LEAVE: Duration = Duration::from_millis(190);
/// То же для всплывающего окна расширения: содержимое гаснет, окно сворачивается (`leave` в bubble.js)
const BUBBLE_LEAVE: Duration = Duration::from_millis(240);
const INNER: &str = "violet:";
const HELLO: &str = "Знакомство";
const DROP_RADIUS: f64 = 16.0;

struct View {
    ctl: ICoreWebView2Controller,
    web: ICoreWebView2,
}

/// Инструменты разработчика вкладки. Их страница занимает всё место вкладки, а сайт стоит в окошке, которое она ему оставила
struct Tools {
    n: u64,
    host: HWND,
    view: Option<View>,
    link: Option<Rc<Link>>,
    place: Option<[f64; 4]>,
    ready: bool,
    /// Чем заняться, когда откроются
    then: What,
    /// Выезжают или уезжают (`true`) с этого времени
    roll: Option<(Instant, bool)>,
    /// Не открылись к этому времени — убираем
    force: Option<Instant>,
}

const ROLL: Duration = Duration::from_millis(240);

impl Tools {
    /// Какая часть панели выехала
    fn part(&self) -> f64 {
        let Some((since, leaving)) = self.roll else { return f64::from(u8::from(self.ready)) };
        let t = (since.elapsed().as_secs_f64() / ROLL.as_secs_f64()).min(1.0);
        if leaving { (1.0 - t).powi(3) } else { 1.0 - (1.0 - t).powi(3) }
    }
    /// Стоят на месте, и сайт ужат до своего окошка
    fn settled(&self) -> bool {
        self.ready && self.roll.is_none()
    }
    fn shut(&self) {
        if let Some(l) = &self.link {
            l.stop();
        }
        if let Some(v) = &self.view {
            let _ = unsafe { v.ctl.Close() };
        }
        let _ = unsafe { DestroyWindow(self.host) };
    }
}

/// Вырез в странице под меню, подсказками или сообщением. Раскрывается, только когда они уже нарисованы под страницей,
/// и сворачивается раньше, чем исчезнут: подложка окна не мелькает
struct Hole {
    key: String,
    rect: [f64; 4],
    since: Instant,
    closing: bool,
}

const HOLE_OPEN: Duration = Duration::from_millis(170);
const HOLE_CLOSE: Duration = Duration::from_millis(120);

impl Hole {
    fn part(&self) -> f64 {
        let t = |d: Duration| (self.since.elapsed().as_secs_f64() / d.as_secs_f64()).min(1.0);
        if self.closing { 1.0 - t(HOLE_CLOSE).powi(2) } else { 1.0 - (1.0 - t(HOLE_OPEN)).powi(3) }
    }
    fn moving(&self) -> bool {
        self.since.elapsed() < if self.closing { HOLE_CLOSE } else { HOLE_OPEN }
    }
    fn now(&self) -> [f64; 4] {
        let ([x, y, w, h], k) = (self.rect, self.part());
        // Сообщение внизу окна поднимается снизу, остальное разворачивается сверху
        [x, if self.key == "toast" { y + h * (1.0 - k) } else { y }, w, h * k]
    }
}

/// Страница проявляется или растворяется
struct Fade {
    host: HWND,
    enter: bool,
    /// Непрозрачность в начале: прерванная смена продолжается с того же места
    from: f64,
    since: Instant,
}

/// Через сколько после открытия страница снимается для стола
const SNAP: Duration = Duration::from_millis(2500);
const FADE: Duration = Duration::from_millis(90);
/// Дольше уже открытую страницу не ждём: занятая скриптами может не рисовать секундами, а прежний её кадр у движка есть
const SWITCH: u64 = 90;

impl Fade {
    fn new(host: HWND, enter: bool, from: f64) -> Self {
        Self { host, enter, from, since: Instant::now() }
    }
    fn over(&self) -> bool {
        self.since.elapsed() >= FADE
    }
    fn now(&self) -> f64 {
        let t = (self.since.elapsed().as_secs_f64() / FADE.as_secs_f64()).min(1.0);
        self.from + (if self.enter { 1.0 } else { 0.0 } - self.from) * t * t * (3.0 - 2.0 * t)
    }
}

fn factor(v: &View) -> f64 {
    let mut z = 1.0;
    let _ = unsafe { v.ctl.ZoomFactor(&mut z) };
    z
}

/// Непрозрачность от 0 до 1 в том виде, в каком её ждёт Windows
fn level(v: f64) -> u8 {
    (v * 255.0).round() as u8
}

/// Прозрачность окна страницы
fn set_alpha(host: HWND, alpha: u8) {
    unsafe {
        let style = GetWindowLongPtrW(host, GWL_EXSTYLE);
        if style & WS_EX_LAYERED.0 as isize == 0 {
            if alpha == 255 {
                return;
            }
            SetWindowLongPtrW(host, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        }
        let _ = SetLayeredWindowAttributes(host, COLORREF(0), alpha, LWA_ALPHA);
    }
}

/// Прежняя страница: остаётся на экране, пока новая не нарисует начало анимации
struct Cover {
    host: HWND,
    /// `None` — вкладка уже закрыта, окно страницы нужно уничтожить
    tab: Option<u64>,
    /// Номер, под которым вкладка была открыта
    was: u64,
    view: Option<View>,
    tools: Option<Tools>,
    /// Страница, которая стояла рядом с ней, и её вкладка: уходят вместе
    mate: Option<(HWND, u64)>,
}

/// Две вкладки рядом: левая, правая и доля ширины у левой
struct Pair {
    left: u64,
    right: u64,
    part: f64,
}

impl Pair {
    fn has(&self, id: u64) -> bool {
        self.left == id || self.right == id
    }
}

/// Закрытая страница, которая докачивает файл: движок обрывает загрузки вместе со страницей
struct Parked {
    page: u64,
    host: HWND,
    view: View,
}

/// Новая страница, которая пока рисуется за краем окна
struct Reveal {
    tab: u64,
    /// Дольше прежнюю страницу не держим: под ней фон браузера
    uncover: Instant,
    /// Показать, даже если страница не отозвалась
    force: Instant,
    /// Крайний срок для страницы, которая всё ещё загружается
    last: Instant,
}

/// Всплывающее окно расширения
struct Bubble {
    n: u64,
    ext: String,
    page: String,
    host: HWND,
    view: Option<View>,
    /// Сколько места просит содержимое
    size: (f64, f64),
    /// Место внутри окна, которое отвёл интерфейс; до этого страница рисуется за краем
    rect: Option<[f64; 4]>,
    ready: bool,
    opened: bool,
    /// Показать, даже если страница не отозвалась
    force: Option<Instant>,
    /// Содержимое доигрывает уход
    leaving: Option<Instant>,
}

enum Later {
    Say(Value),
    Key(Shortcut),
}

/// Вкладка, которую не дали открыть: её адрес помним, пока видно сообщение
struct Held {
    n: u64,
    opener: u64,
    background: bool,
    url: String,
    until: Instant,
}

struct Tab {
    id: u64,
    url: String,
    title: String,
    icon: String,
    loading: bool,
    /// Загрузка идёт, и показывать ещё нечего: вместо значка бегут точки
    waiting: bool,
    asleep: bool,
    /// Закреплённые стоят в начале полосы и занимают место одного значка
    pinned: bool,
    muted: bool,
    /// Сейчас в ней играет звук
    sound: bool,
    /// На этой странице уже что-то играло: у вкладки есть пульт
    played: bool,
    /// Когда с вкладки уходили, на ней оставался недописанный текст
    draft: bool,
    /// Громкость вкладки, от 0 до 1
    loud: f64,
    /// Инкогнито: ни истории, ни сеанса, а данные сайтов движок держит в памяти до закрытия последней такой вкладки
    private: bool,
    /// Последний начатый переход и тот, чей документ сейчас во вкладке
    nav: u64,
    doc: u64,
    host: Option<HWND>,
    view: Option<View>,
    tools: Option<Tools>,
    /// Ключ скрипта анимации, подключённого к странице
    script: Option<String>,
    /// Скрипт тёмного режима: для каких настроек подключён и его ключ (пустой — ответ ещё не пришёл)
    dark: Option<(u32, String)>,
    popup: Option<Popup>,
    /// Куда вела ссылка, по которой здесь щёлкнули последней, и когда
    clicked: Option<(String, Instant)>,
    /// Открыта страницей: её первый документ может не суметь сообщить о готовности
    opened: bool,
    /// Когда страница падала в последний раз
    crashed: Option<Instant>,
    finder: Option<ICoreWebView2Find>,
    /// Вкладка, которая открыла эту, и пора ли вернуться к ней после закрытия
    opener: Option<u64>,
    back: bool,
    /// Скрипт паролей ещё не подключён
    bare: bool,
    /// Открытый ролик YouTube и вставки спонсоров в нём
    clip: (Option<String>, Vec<skip::Cut>),
    /// Сколько сообщений показала эта страница и велено ли их больше не показывать
    talks: u32,
    /// Введённое в форму входа: сохраним, если вход удастся. Имя сайт мог спросить на отдельном шаге
    typed: Option<Typed>,
    named: (String, String),
    hush: bool,
    seen: Instant,
    /// Где её карточка лежит на столе, если карточки двигали
    spot: Option<(f64, f64)>,
}

impl Tab {
    fn sounds(&self) -> bool {
        self.sound && !self.muted && self.view.is_some()
    }
    /// Вкладка без страницы: её содержимое рисует сам интерфейс (стартовый экран, настройки, история)
    fn inner(&self) -> bool {
        (self.url.is_empty() || self.url.starts_with(INNER)) && self.popup.is_none() && self.host.is_none()
    }
    /// Сайт и его инструменты
    fn views(&self) -> impl Iterator<Item = &View> {
        self.view.iter().chain(self.tools.as_ref().and_then(|t| t.view.as_ref()))
    }
    /// Усыпляет страницу: она перестаёт тратить процессор и отдаёт память
    fn nap(&mut self) -> bool {
        let Some(v) = self.view.as_ref().filter(|_| !self.asleep) else { return false };
        let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
        if !v.web.cast::<ICoreWebView2_3>().is_ok_and(|w| unsafe { w.TrySuspend(&done) }.is_ok()) {
            return false;
        }
        self.asleep = true;
        true
    }
    /// Новая вкладка, в которой ещё ничего не открыто
    fn blank(&self) -> bool {
        self.url.is_empty() && self.inner()
    }
}

/// Окно диспетчера задач
struct Solo {
    window: Window,
    view: Option<View>,
}

/// Его размер при открытии
const SOLO: (f64, f64) = (600.0, 640.0);

impl Solo {
    fn fit(&self) {
        let (size, Some(v)) = (self.window.inner_size(), &self.view) else { return };
        if size.width > 0 && size.height > 0 {
            let _ = unsafe { v.ctl.SetBounds(RECT { left: 0, top: 0, right: size.width as i32, bottom: size.height as i32 }) };
        }
    }
}

/// За какой край тянут окно
fn side(edge: &str) -> ResizeDirection {
    use ResizeDirection::*;
    match edge { "n" => North, "s" => South, "e" => East, "w" => West, "ne" => NorthEast, "nw" => NorthWest, "sw" => SouthWest, _ => SouthEast }
}

struct App {
    bus: Bus,
    solid: bool,
    window: Window,
    holes: Vec<Hole>,
    rims: RefCell<Vec<Rim>>,
    /// Скачанное летит к кнопке загрузок; до ответа интерфейса известно только, откуда
    fly: Option<Fly>,
    fly_from: Option<(f64, f64)>,
    /// Диспетчер задач: замеры и когда следующий
    meter: Meter,
    solo: Option<Solo>,
    want_solo: bool,
    tasks_at: Option<Instant>,
    /// Вырез только что двигался: последний кадр ещё не показан
    rolling: bool,
    pairs: Vec<Pair>,
    /// Вкладка, которая сейчас на экране рядом с активной
    beside: Option<u64>,
    /// Обе страницы пары появляются вместе, а не одна рядом с уже открытой
    joint: bool,
    /// Вкладка уже на экране: её соседку закрыли, и место просто становится шире
    stay: Option<u64>,
    fade: Option<Fade>,
    /// Открывается страница самого браузера: прежняя стоит на месте, пока интерфейс не нарисует новую, но не дольше этого срока
    veil: Option<Instant>,
    otp: Otp,
    passes: Passes,
    /// Спросить, сохранить ли пароль
    offers: Vec<Offer>,
    /// Вкладки, которые закроются, если страница не скажет о недописанном тексте, и до каких пор ждать ответа
    checks: Vec<(u64, Instant)>,
    /// Что нажали, пока страница отвечала: выполнится следом, по порядку
    later: Vec<Later>,
    /// То же самое, когда закрывают окно
    quitting: Option<(Vec<u64>, Instant)>,
    /// Вопросы о недописанном: номер, вкладка и закрывают ли всё окно
    drafts: Vec<(u64, u64, bool)>,
    /// Окно разрешили закрыть вместе с недописанным
    drafts_ok: bool,
    /// Вкладка, которую сайт открыл сам: ждёт, не захочет ли её человек
    held: Option<Held>,
    held_last: u64,
    /// Кому и куда открывать вкладки уже разрешили, пока Lumi открыт
    pardons: Vec<(String, String)>,
    /// Карточки стола, на которых идёт видео
    live: Vec<webview::Live>,
    /// Вкладка, чьё видео сейчас в окошке
    floating: Option<u64>,
    /// Чьё видео сейчас в окошке, кто бы его ни открыл; где окошко стоит и когда это проверить снова
    pip: Option<(u64, Option<RECT>, Instant)>,
    /// Окошко закрылось под мышью: `true` — на кнопке возврата, `false` — на крестике
    pip_hit: Option<bool>,
    /// Видео вернули мы сами: это не просьба открыть вкладку
    pip_ours: Option<Instant>,
    /// Слушает музыку для волны на вкладке, только пока она видна
    ear: Option<sound::Ear>,
    /// Обложки, которые ещё скачиваются
    arts: Vec<(String, Receiver<Option<Vec<u8>>>)>,
    engine: u32,
    /// Ждём, пока на этой вкладке выделят текст: он сразу скопируется
    grab: Option<(u64, u64)>,
    grabs: u64,
    /// Открыт стол с карточками вкладок: страницы стоят за краем окна
    desk: bool,
    /// Со стола ушли: интерфейс уберёт его, когда страница встанет на место
    desk_out: bool,
    /// Когда снять открытую страницу для стола и когда снимали в последний раз
    snap_at: Option<Instant>,
    snapped: Option<Instant>,
    /// Что переводим, чем это кончилось и откуда ждём ответ
    phrase: String,
    translated: String,
    translating: Option<Receiver<Option<translate::Done>>>,
    skips: Skips,
    /// Сайт, чью страницу сняли, чтобы найти QR
    otp_from: String,
    /// Вкладка, содержимое которой доигрывает уход, и время, когда её закрыть
    closing: Option<(u64, Instant)>,
    bubble: Option<Bubble>,
    /// Номер последней панели инструментов и цвета для неё
    tools_n: u64,
    look: Value,
    /// Цвет рамки всплывающего окна, как у меню
    bubble_edge: String,
    cover: Option<Cover>,
    /// Страница под `cover`: та ещё не успела проявиться до конца, а её уже сменили
    below: Option<Cover>,
    reveal: Option<Reveal>,
    /// Когда закрыть окно
    leaving: Option<Instant>,
    store: Store,
    /// Закладки изменились, интерфейс о них ещё не знает
    marks_new: bool,
    /// Есть что показать на панели закладок
    marked: bool,
    settings: Settings,
    /// Сайты, которые тёмный режим не трогает; из инкогнито — только до выхода
    lit: Vec<String>,
    ads: Rc<Ads>,
    lit_private: Vec<String>,
    /// Что велено страницам (обычным и инкогнито) и номер этих настроек; 0 — режим ещё не включали
    dark_cfg: [Value; 2],
    dark_ver: u32,
    styles: Styles,
    extensions: Vec<Extension>,
    /// Готовое описание расширений для интерфейса, чтобы не читать manifest.json при каждом обновлении
    extensions_json: Value,
    /// Папка расширений из магазина
    packs: PathBuf,
    /// Номер расширения, которое сейчас скачивается, и откуда ждать результат
    fetching: Option<(String, Receiver<Result<Pack, String>>)>,
    /// Скачано и ждёт согласия
    offer: Option<Pack>,
    /// Отдано движку, ответа ещё нет
    adding: Option<Pack>,
    removing: Option<String>,
    /// Расширение, чей пакет страница попыталась скачать обычным файлом
    wanted: Option<String>,
    downs: Downs,
    parked: Vec<Parked>,
    asks: Vec<Ask>,
    asked: u64,
    rights: Value,
    /// Масштаб сайтов, где он не 100%
    zooms: HashMap<String, f64>,
    /// Ссылки из других программ открывает Lumi
    home: bool,
    /// Папка для новой версии, сама она, идущая проверка и чем закончилась последняя
    fresh_dir: PathBuf,
    fresh: Option<update::Ready>,
    looking: Option<Receiver<Result<Option<update::Ready>, String>>>,
    looked: String,
    /// Проверяли по просьбе человека: ответить нужно в любом случае
    look_said: bool,
    look_at: Instant,
    env: Option<ICoreWebView2Environment>,
    shell_ctl: Option<View>,
    tabs: Vec<Tab>,
    active: Option<u64>,
    next_id: u64,
    /// Закрытые вкладки, последняя в конце
    closed: Vec<SavedTab>,
    fullscreen: bool,
    /// Окно сейчас сплошное: на весь экран открыт сайт
    opaque: bool,
    /// `None` — вкладки не засыпают
    sleep_after: Option<Duration>,
    checked: Instant,
    push: bool,
    unsaved: Option<Instant>,
    quit: bool,
    /// Движок упал: после выхода запуститься снова. `reborn` — это и есть такой запуск
    again: bool,
    reborn: bool,
    born: Instant,
}

fn hwnd(w: &Window) -> HWND {
    HWND(w.hwnd() as *mut _)
}

/// Автоматические проверки запускают окно за пределами экрана, не отбирая фокус у того, кто работает за компьютером
fn in_background() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VIOLET_BACKGROUND").is_some()
}

fn glass(w: &Window) -> bool {
    let set = |attr: i32, v: i32| unsafe {
        let _ = DwmSetWindowAttribute(hwnd(w), DWMWINDOWATTRIBUTE(attr), (&raw const v).cast(), 4);
    };
    set(20, 1); // тёмная тема рамки
    set(33, 2); // скруглённые углы
    // Без акрила (Windows 10) сквозь стекло был бы виден голый рабочий стол
    let acrylic = 3i32;
    let r = unsafe { DwmSetWindowAttribute(hwnd(w), DWMWINDOWATTRIBUTE(38), (&raw const acrylic).cast(), 4) };
    r.is_ok() && !(cfg!(debug_assertions) && std::env::var_os("VIOLET_SOLID").is_some())
}

/// Под сайтом на весь экран окно сплошное: поля вокруг видео движок не закрашивает, и сквозь стекло был бы виден рабочий стол
fn opaque(w: &Window, on: bool) {
    let set = |attr: i32, v: i32| unsafe {
        let _ = DwmSetWindowAttribute(hwnd(w), DWMWINDOWATTRIBUTE(attr), (&raw const v).cast(), 4);
    };
    set(33, if on { 1 } else { 2 }); // углы
    set(34, if on { -2 } else { -1 }); // обводка окна
    set(38, if on { 1 } else { 3 }); // акрил
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        let _ = DwmEnableBlurBehindWindow(hwnd(w), &DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: (!on).into(), hRgnBlur: region, fTransitionOnMaximized: false.into() });
        let _ = DeleteObject(region.into());
    }
}

/// Закрашивает подложку страницы, в том числе под самим движком
fn underlay(h: HWND, color: u32) {
    unsafe {
        let dc = GetDCEx(Some(h), None, DCX_CACHE);
        let mut r = RECT::default();
        if !dc.is_invalid() && GetClientRect(h, &mut r).is_ok() {
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(dc, &r, brush);
            let _ = DeleteObject(brush.into());
        }
        ReleaseDC(Some(h), dc);
    }
}

/// Цвет под страницей, пока она не нарисована
const UNDER: u32 = 0x0024_161A;

/// Метка наших посылок: «LUMI»
const LINK: usize = 0x4C55_4D49;

/// Отдаёт ссылку уже запущенному Lumi
pub fn pass(to: HWND, link: &str) {
    let text: Vec<u16> = link.encode_utf16().take(32_000).collect();
    let data = COPYDATASTRUCT { dwData: LINK, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as *mut _ };
    unsafe { SendMessageTimeoutW(to, WM_COPYDATA, WPARAM(0), LPARAM((&raw const data) as isize), SMTO_ABORTIFHUNG, 5000, None) };
}

fn catch_links(h: HWND, bus: &Bus) {
    // Окно живёт столько же, сколько программа, поэтому очередь отдаём ему насовсем
    let own = Box::into_raw(Box::new(bus.clone())) as usize;
    let _ = unsafe { SetWindowSubclass(h, Some(link_proc), LINK, own) };
}

unsafe extern "system" fn link_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, bus: usize) -> LRESULT {
    if m == WM_COPYDATA {
        let d = unsafe { &*(l.0 as *const COPYDATASTRUCT) };
        if d.dwData == LINK && !d.lpData.is_null() && d.cbData <= 64_000 {
            let text = unsafe { std::slice::from_raw_parts(d.lpData.cast::<u16>(), d.cbData as usize / 2) };
            unsafe { &*(bus as *const Bus) }.send(Ev::Link(String::from_utf16_lossy(text)));
            return LRESULT(1);
        }
    }
    unsafe { DefSubclassProc(h, m, w, l) }
}

unsafe extern "system" fn host_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

pub fn run(dir: PathBuf) -> ! {
    let base = dir.join("violet.db");
    let store = Store::open(&base).or_else(|e| {
        // Испорченный файл не должен навсегда закрыть вход: откладываем его в сторону и начинаем новый
        if !Store::spoiled(&base) {
            return Err(e);
        }
        let aside = Store::set_aside(&base)?;
        if !in_background() {
            warn(&format!("Файл с закладками, историей и кодами повреждён. Lumi начал новый, а прежний сохранил здесь:\n{}", aside.display()));
        }
        Store::open(&base)
    });
    let store = store.unwrap_or_else(|e| fatal(&format!("Не удалось открыть базу данных: {e}")));
    let event_loop = EventLoop::new();
    let bus = Bus::new(event_loop.create_proxy());

    let (width, height) = store
        .get("size")
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
        .unwrap_or((1280.0, 820.0));
    let window = WindowBuilder::new()
        .with_title("Lumi")
        .with_window_icon(Icon::from_resource(1, Some(PhysicalSize::new(16, 16))).ok())
        .with_taskbar_icon(Icon::from_resource(1, Some(PhysicalSize::new(bar_icon(), bar_icon()))).ok())
        .with_window_classname(CLASS)
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(560.0, 360.0))
        .with_maximized(store.get("maximized").as_deref() == Some("1"))
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_transparent(true)
        // Чёрный здесь прозрачен: сквозь него видно акрил
        .with_background_color((0, 0, 0, 0))
        .with_visible(false)
        .with_focused(!in_background())
        .build(&event_loop)
        .unwrap_or_else(|e| fatal(&format!("Не удалось создать окно: {e}")));
    let solid = !glass(&window);
    if in_background() {
        window.set_outer_position(PhysicalPosition::new(-8000, 0));
        unsafe { SetWindowLongPtrW(hwnd(&window), GWL_EXSTYLE, GetWindowLongPtrW(hwnd(&window), GWL_EXSTYLE) | WS_EX_NOACTIVATE.0 as isize) };
    }
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(host_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hbrBackground: CreateSolidBrush(COLORREF(UNDER)),
            lpszClassName: HOST_CLASS,
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(host_proc), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), lpszClassName: BUBBLE_CLASS, ..Default::default() });
    }
    if let Err(e) = webview::create_env(&dir.join("WebView2"), &bus) {
        fatal(&format!("Не удалось запустить WebView2: {e}"));
    }

    let settings = Settings::parse(store.get("settings").as_deref());
    let reborn = std::env::args().nth(1).as_deref() == Some(AGAIN);
    let restore = settings.on("restore") || reborn;
    let lit = store.get("lit").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let field = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
    let closed = store.get("closed").and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok()).unwrap_or_default().iter()
        .map(|v| SavedTab { url: field(v, "url"), title: field(v, "title"), icon: field(v, "icon"), pinned: false }).collect();
    let free = store.get("ads_free").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let ads = Ads::new(dir.join("Filters"), &bus, settings.on("ads"), settings.on("cookies"), free, !in_background());
    let zooms = store.get("zooms").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    catch_links(hwnd(&window), &bus);
    let mut app = App {
        ads,
        bus,
        solid,
        window,
        holes: vec![],
        rims: RefCell::default(),
        fly: None,
        fly_from: None,
        meter: Meter::default(),
        solo: None,
        want_solo: false,
        tasks_at: None,
        rolling: false,
        pairs: vec![],
        beside: None,
        joint: false,
        stay: None,
        fade: None,
        veil: None,
        otp: Otp::load(&store),
        passes: Passes::load(&store),
        offers: vec![],
        checks: vec![],
        later: vec![],
        quitting: None,
        drafts: vec![],
        drafts_ok: false,
        held: None,
        held_last: 0,
        pardons: Vec::new(),
        live: Vec::new(),
        floating: None,
        pip: None,
        pip_hit: None,
        pip_ours: None,
        arts: vec![],
        ear: None,
        engine: 0,
        grab: None,
        grabs: 0,
        desk: false,
        desk_out: false,
        snap_at: None,
        snapped: None,
        phrase: String::new(),
        translated: String::new(),
        translating: None,
        skips: Skips::new(),
        otp_from: String::new(),
        closing: None,
        bubble: None,
        bubble_edge: String::new(),
        tools_n: 0,
        look: Value::Null,
        cover: None,
        below: None,
        reveal: None,
        leaving: None,
        marked: !store.bookmarks().is_empty() || !store.folders().is_empty(),
        marks_new: true,
        downs: Downs::load(&store),
        store,
        settings,
        extensions: vec![],
        extensions_json: json!([]),
        packs: dir.join("Extensions"),
        lit,
        lit_private: vec![],
        dark_cfg: Default::default(),
        dark_ver: 0,
        styles: Styles::new(),
        fetching: None,
        offer: None,
        adding: None,
        removing: None,
        wanted: None,
        parked: vec![],
        asks: vec![],
        asked: 0,
        rights: json!([]),
        zooms,
        home: home::chosen(),
        fresh_dir: dir.join("Update"),
        fresh: None,
        looking: None,
        looked: String::new(),
        look_said: false,
        look_at: Instant::now() + Duration::from_secs(20),
        env: None,
        shell_ctl: None,
        tabs: vec![],
        active: None,
        next_id: 1,
        closed,
        fullscreen: false,
        opaque: false,
        sleep_after: None,
        checked: Instant::now(),
        push: false,
        unsaved: None,
        quit: false,
        again: false,
        reborn,
        born: Instant::now(),
    };
    app.sweep_packs();
    // Восстановленные вкладки остаются лёгкими: движок получает только активная
    let (saved, active) = app.store.load_session();
    // Знакомимся один раз и только с новым человеком
    let met = app.store.get("met");
    let meet = !reborn && (!in_background() || (cfg!(debug_assertions) && std::env::var_os("VIOLET_MEET").is_some()))
        && match met.as_deref() { None => saved.is_empty() && app.store.get("settings").is_none(), Some(m) => m == "wait" };
    // Закреплённые вкладки возвращаются, даже если остальные восстанавливать не просили
    for s in saved.into_iter().filter(|s| restore || s.pinned) {
        let id = app.add_tab(s.url, None, None);
        let t = app.tab_mut(id).unwrap();
        (t.title, t.icon, t.pinned) = (s.title, s.icon, s.pinned);
    }
    if restore {
        let spots: Vec<(usize, f64, f64)> = app.store.get("spots").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        for (i, x, y) in spots {
            if let Some(t) = app.tabs.get_mut(i) {
                t.spot = Some((x, y));
            }
        }
        let pairs: Vec<(usize, usize, f64)> = app.store.get("pairs").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        for (l, r, part) in pairs {
            if let (Some(l), Some(r)) = (app.tabs.get(l).map(|t| t.id), app.tabs.get(r).map(|t| t.id))
                && l != r && !app.pairs.iter().any(|p| p.has(l) || p.has(r))
            {
                app.pairs.push(Pair { left: l, right: r, part: part.clamp(0.2, 0.8) });
            }
        }
    }
    app.active = app.tabs.get(active).or(app.tabs.last()).filter(|_| restore).map(|t| t.id);
    if let Some(arg) = std::env::args().nth(1).filter(|_| !reborn) {
        // Первый запуск ради ссылки: сначала она, знакомство в следующий раз
        if meet {
            let _ = app.store.set("met", "wait");
        }
        app.active = Some(app.add_tab(input::outside(&arg, app.settings.str("engine")), None, None));
    } else if meet {
        let id = app.add_tab(format!("{INNER}hello"), None, None);
        app.tab_mut(id).unwrap().title = HELLO.into();
        app.active = Some(id);
        let _ = app.store.set("met", "yes");
    } else if met.is_none() {
        let _ = app.store.set("met", "yes");
    }

    let mut finished = false;
    event_loop.run(move |event, target, flow| {
        // Цикл присылает события и после выхода; второе сохранение затёрло бы сессию пустым списком
        if finished {
            *flow = ControlFlow::Exit;
            return;
        }
        match event {
            Event::UserEvent(()) => {
                app.drain();
                app.update_came();
            }
            Event::MainEventsCleared => app.tick(),
            Event::WindowEvent { window_id, event, .. } if window_id == app.window.id() => match event {
                WindowEvent::CloseRequested => app.begin_quit(false),
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    app.close_bubble();
                    app.layout();
                    app.push = true;
                    app.touch();
                }
                WindowEvent::ThemeChanged(_) => {
                    app.apply_settings();
                    app.push = true;
                }
                WindowEvent::Moved(_) => app.moved(),
                // Если окно активировали щелчком, фокус решает сам щелчок (например, по адресной строке)
                WindowEvent::Focused(true) => {
                    // В окне Windows могли выбрать другой браузер
                    if app.home != home::chosen() {
                        app.home = !app.home;
                        app.push = true;
                    }
                    if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0 {
                        app.focus();
                    }
                }
                _ => {}
            },
            Event::WindowEvent { window_id, event, .. } if app.solo.as_ref().is_some_and(|s| s.window.id() == window_id) => app.solo_event(&event),
            _ => {}
        }
        if std::mem::take(&mut app.want_solo) {
            app.open_solo(target);
        }
        app.finish_leaving();
        app.animate();
        if app.push {
            app.push_state();
        }
        if app.quit {
            app.shutdown();
            if app.again && let Ok(me) = std::env::current_exe() {
                let _ = std::process::Command::new(me).arg(AGAIN).spawn();
            }
            finished = true;
            *flow = ControlFlow::Exit;
        } else {
            let wait = if app.unsaved.is_some() { 1 } else { app.sleep_after.map_or(30, |d| d.as_secs().clamp(1, 30)) };
            let wait = Instant::now() + Duration::from_secs(wait);
            let leaving = app
                .closing
                .map(|(_, at)| at)
                .into_iter()
                .chain(app.leaving)
                .chain(app.checks.iter().map(|c| c.1))
                .chain(app.quitting.as_ref().map(|q| q.1))
                .chain(app.bubble.as_ref().and_then(|b| b.leaving.or(b.force)))
                .chain(app.cover.as_ref().and(app.reveal.as_ref()).map(|r| r.uncover))
                .chain(app.reveal.as_ref().map(|r| r.force))
                .chain(app.veil.filter(|_| app.below.is_none()))
                .chain(app.tabs.iter().filter_map(|t| t.tools.as_ref()?.force))
                .chain(app.tasks_at)
                .chain(app.snap_at)
                .chain(app.pip.map(|p| p.2))
                .chain(app.held.as_ref().map(|h| h.until))
                .chain((app.fade.is_some() || app.fly.is_some() || app.tools().is_some_and(|t| t.roll.is_some()) || app.rolling || app.holes.iter().any(Hole::moving)).then(|| Instant::now() + Duration::from_millis(8)))
                .min();
            *flow = ControlFlow::WaitUntil(leaving.map_or(wait, |at| at.min(wait)));
        }
    })
}

/// Размер значка в панели задач. Другой Windows ужимает сама, и он мутнеет
pub fn bar_icon() -> u32 {
    unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() * 24 / 96 }
}

impl App {
    fn tab(&self, id: u64) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
    fn tab_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    fn index(&self) -> Option<usize> {
        self.tabs.iter().position(|t| Some(t.id) == self.active)
    }
    fn active_web(&self) -> Option<&ICoreWebView2> {
        self.tab(self.active?)?.view.as_ref().map(|v| &v.web)
    }
    /// Сессию нужно сохранить (запись откладывается, чтобы не писать на каждый чих)
    fn touch(&mut self) {
        self.unsaved.get_or_insert_with(Instant::now);
    }

    fn drain(&mut self) {
        self.fetched();
        self.translation_came();
        for (id, video, cuts) in self.skips.came() {
            if let Some(t) = self.tab_mut(id).filter(|t| t.clip.0.as_ref() == Some(&video)) {
                t.clip.1 = cuts;
                self.push = true;
                self.cut_clip(id);
            }
        }
        self.arts_came();
        match self.otp.answer() {
            Some(Ok(then)) => self.message(&then),
            Some(Err(why)) => self.post(json!({"t": "otp_no", "text": why})),
            None => {}
        }
        if self.ads.poll() {
            self.ads.redo(&self.bus, !in_background());
            self.reset_ads();
            self.push = true;
        }
        for (id, css) in self.styles.ready(&self.bus) {
            self.post_page(id, &css);
        }
        while let Some(ev) = self.bus.next() {
            self.handle(ev);
        }
        self.hear();
    }

    fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::Env(Ok(env)) => {
                if let Err(e) = webview::create_shell(&env, hwnd(&self.window), SHELL_HTML, &self.bus) {
                    fatal(&format!("Не удалось создать интерфейс: {e}"));
                }
                self.env = Some(env);
                if let Some(id) = self.active {
                    self.activate(id);
                }
            }
            Ev::Env(Err(e)) => fatal(&format!("Не удалось запустить WebView2: {e}")),
            Ev::Shell(Err(e)) => fatal(&format!("Не удалось создать интерфейс: {e}")),
            Ev::Shell(Ok(ctl)) => {
                let Ok(web) = (unsafe { ctl.CoreWebView2() }) else { return };
                // Окно пока скрыто; включаем отрисовку явно, когда его показываем, иначе WebView2 её не начнёт
                let _ = unsafe { ctl.SetIsVisible(false) };
                let mut engine = 0;
                if unsafe { web.BrowserProcessId(&mut engine) }.is_ok() {
                    float::watch(engine);
                    self.engine = engine;
                }
                let _ = profile::list_extensions(&web, &self.bus);
                self.shell_ctl = Some(View { ctl, web });
                self.apply_settings();
                self.layout();
            }
            Ev::Page(id, made) => self.page_ready(id, made),
            Ev::Message(m) => {
                if let Ok(m) = serde_json::from_str::<Value>(&m) {
                    self.message(&m);
                }
            }
            Ev::Key(k) => self.shortcut(k),
            Ev::Changed(id) => self.refresh(id),
            Ev::Arrived(id, nav) => {
                let first = self.tab_mut(id).is_some_and(|t| {
                    (t.talks, t.hush, t.played, t.draft) = (0, false, t.sound, false);
                    std::mem::replace(&mut t.doc, nav) == 0
                });
                self.refresh(id);
                self.apply_zoom(id);
                if let Some((v, loud)) = self.tab(id).filter(|t| t.loud < 1.).and_then(|t| Some((t.view.as_ref()?, t.loud))) {
                    webview::play(&v.web, id, "volume", loud, &self.bus);
                }
                // Вкладке, открытой ссылкой, движок отдаёт окно пустой страницы и подключённые скрипты в нём не повторяет
                if first {
                    self.tell_dark(id, false);
                    if let Some(v) = self.tab(id).filter(|t| t.script.is_some()).and_then(|t| t.view.as_ref()) {
                        let _ = webview::animate_now(&v.web, "open");
                    }
                }
            }
            Ev::Started(id, nav) => {
                if let Some(t) = self.tab_mut(id) {
                    t.nav = nav;
                    (t.loading, t.waiting) = (true, true);
                    self.push = true;
                }
                // Прежняя страница ответа о доступе уже не ждёт
                self.asks.retain(|a| a.tab != id || a.stops());
                // Человек пошёл дальше и на вопрос о пароле не ответил
                self.offers.retain(|o| o.tab != id || o.typed.at.elapsed() < Duration::from_secs(40));
                self.post(json!({"t": "logins", "on": false, "list": []}));
            }
            Ev::Finished(id, nav, ok) => {
                self.refresh(id);
                if self.active == Some(id) {
                    self.snap_at = Some(Instant::now() + SNAP);
                }
                let Some(t) = self.tab_mut(id) else { return };
                // Поисковики сначала отдают пустую страницу, а она сразу ведёт дальше: ждём следующую
                if t.nav != 0 && nav != t.nav {
                    return;
                }
                (t.loading, t.waiting) = (false, false);
                // PDF и другие страницы без анимации о готовности не сообщают
                // Сразу после запуска движок рисует первый кадр заметно позже, чем загрузит страницу
                let wait = if t.script.is_some() { 1200 } else { 400 };
                self.show_within(id, wait);
                if let Some(t) = self.tab(id).filter(|t| t.typed.is_some())
                    && let Some(v) = &t.view
                {
                    let _ = webview::login_left(&v.web, id, &self.bus);
                }
                // Страница могла вернуться из памяти движка с прежними настройками
                self.tell_dark(id, true);
                let Some(t) = self.tab(id) else { return };
                let (url, title, private) = (t.url.clone(), t.title.clone(), t.private);
                if ok && !private && url.starts_with("http") && self.settings.on("history") {
                    self.store.visit(&url, &title);
                }
                self.push = true;
            }
            Ev::Icon(id, icon) => {
                if let Some(t) = self.tab_mut(id) {
                    t.icon = icon.clone();
                    let url = t.url.clone();
                    if !icon.is_empty() && !t.private && url.starts_with("http") {
                        self.marks_new |= self.store.bookmark_icon(&url, &icon);
                        if self.settings.on("history") {
                            self.store.set_icon(input::host(&url), &icon);
                        }
                    }
                    self.push = true;
                    self.touch();
                }
            }
            Ev::Popup { opener, background, asked, popup } => {
                let url = text(|p| unsafe { popup.args.Uri(p) });
                if self.stray(opener, &url, asked) { self.hold(opener, background, url, popup) } else { self.let_in(opener, background, url, Some(popup)) }
            }
            Ev::Clicked(id, site) => {
                if let Some(t) = self.tab_mut(id) {
                    t.clicked = Some((site, Instant::now()));
                }
            }
            Ev::Live(id, data, n) => {
                if self.live.iter().any(|l| l.id == id) {
                    self.post(json!({"t": "live", "id": id, "data": data, "n": n}));
                }
            }
            Ev::Fullscreen(id, on) => {
                if Some(id) == self.active {
                    self.set_fullscreen(on);
                }
            }
            // Окно входа закрывает себя само: возвращаемся туда, откуда входили
            Ev::Close(id) => {
                if let Some(t) = self.tab_mut(id) {
                    t.back = true;
                }
                self.close_sure(id);
            }
            Ev::Ask(a) => self.asked_by(a),
            Ev::Login(id, from, said) => self.login_says(id, &from, &serde_json::from_str(&said).unwrap_or_default()),
            Ev::LoginLeft(id, true) => {
                if let Some(t) = self.tab_mut(id) {
                    t.typed = t.typed.take().filter(|t| t.fresh);
                }
            }
            Ev::LoginLeft(id, false) => self.offer_login(id),
            Ev::Play(id, mut now) => {
                if now.is_object() {
                    (now["t"], now["id"]) = (json!("play"), json!(id));
                    self.post(now);
                }
            }
            Ev::Floated(id, now) => {
                if now == "on" {
                    self.floating = Some(id);
                    if self.active == Some(id) {
                        // Вернулись раньше, чем видео успело уйти
                        self.float_back(id);
                    }
                }
            }
            Ev::Pip(id, now) => self.pip_says(id, &now),
            // Щёлкнули по странице, которая стоит рядом
            Ev::Focused(id) => {
                if self.beside == Some(id) {
                    self.activate(id);
                }
            }
            Ev::Draft(id, left) => self.draft_says(id, left),
            Ev::Sound(id, on) => {
                if let Some(t) = self.tab_mut(id) {
                    t.sound = on;
                    t.played |= on;
                    self.push = true;
                }
            }
            Ev::Translate(id, said) => {
                if self.active == Some(id) {
                    self.focus_shell();
                    self.translate_text(&said, None);
                }
            }
            Ev::Grabbed(id, n, got) => {
                if self.grab.take_if(|g| *g == (id, n)).is_some() {
                    self.push = true;
                    let cut: Value = serde_json::from_str(&got).unwrap_or_default();
                    let text = cut["text"].as_str().unwrap_or("").to_owned();
                    if cut.is_null() {
                        self.notice("Копирование выключено");
                    } else if !text.is_empty() {
                        self.text_read(&text, true);
                        // Снимок места пригодится, если оно нужно картинкой
                        if let Some(web) = self.active_web() {
                            let _ = webview::shot(web, cut, &self.bus);
                        }
                    } else if let Some(web) = self.active_web() {
                        self.focus_shell();
                        self.post(json!({"t": "read", "busy": true}));
                        if webview::shot(&web, cut, &self.bus).is_err() {
                            self.text_read("", false);
                        }
                    }
                }
            }
            Ev::Logged(what) => match what.as_str() {
                "all" => {}
                "name" => self.notice("Имя вписано. Пароль впишу на следующем шаге, щёлкни по его полю"),
                _ => self.notice("Поля для входа не нашлись"),
            },
            Ev::Rights(list) => {
                self.rights = list;
                self.push = true;
            }
            Ev::Found(id, n, at) => {
                if self.active == Some(id) {
                    self.post(json!({"t": "found", "n": n, "at": at}));
                }
            }
            Ev::Zoom(id) => self.zoomed(id),
            Ev::Link(link) => {
                if self.window.is_minimized() {
                    self.window.set_minimized(false);
                }
                if !link.trim().is_empty() && link != AGAIN {
                    self.close_bubble();
                    let id = self.add_tab(input::outside(&link, self.settings.str("engine")), None, None);
                    self.activate(id);
                }
            }
            Ev::Extensions(list) => {
                // WebView2 перечисляет и свои служебные расширения; показываем только установленные здесь
                if let Some(id) = self.removing.take().filter(|id| !list.iter().any(|e| e.id == *id)) {
                    self.store.forget_extension(&id);
                    self.sweep_packs();
                }
                self.extensions = list.into_iter().filter(|e| self.store.extension_dir(&e.id).is_some()).collect();
                self.describe_extensions();
            }
            Ev::ExtensionAdded(e, dir) => {
                self.store.set_extension_dir(&e.id, &dir);
                self.adding = None;
                self.sweep_packs();
                self.notice(&format!("Установлено: {}", e.name));
                // Обновление не должно включать то, что было выключено
                if self.extensions.iter().any(|x| x.id == e.id && !x.enabled)
                    && let Some(s) = &self.shell_ctl
                {
                    let _ = profile::change_extension(&s.web, e.id.clone(), Some(false), &self.bus);
                }
                self.extensions.retain(|x| x.id != e.id);
                self.extensions.push(e);
                self.describe_extensions();
            }
            Ev::Notice(s) => self.notice(&s),
            Ev::Bubble(n, say) => self.bubble_says(n, say),
            Ev::Tools(n, say) => self.tools_say(n, say),
            Ev::SoloMade(made) => self.solo_made(made),
            Ev::Solo(m) => {
                if let Ok(m) = serde_json::from_str::<Value>(&m) {
                    self.solo_says(&m);
                }
            }
            Ev::Procs(list) => self.show_tasks(&list),
            Ev::Inspect(id, what) => {
                if self.active == Some(id) {
                    self.open_tools(what);
                }
            }
            Ev::Content(id) => {
                if self.tab(id).is_some_and(|t| !t.clip.1.is_empty()) {
                    self.cut_clip(id);
                }
                // В окне, которое открыл сайт, подключённых скриптов на первой странице нет, а входят как раз там
                let bus = self.bus.clone();
                if let Some(t) = self.tab_mut(id).filter(|t| t.bare && t.url.starts_with("http")) {
                    t.bare = false;
                    if let Some(v) = &t.view {
                        webview::listen(&v.web, id, &bus);
                    }
                }
                if let Some(t) = self.tab_mut(id) {
                    t.waiting = false;
                    self.push = true;
                }
                // Без анимации сайтов страница о первом кадре не сообщает: показываем вскоре после разметки
                if self.tab(id).is_some_and(|t| (t.script.is_none() || t.opened) && t.doc == t.nav) {
                    self.show_within(id, 150);
                }
            }
            // Кадр прослойки, с которой уже уходим, не показываем; но и ждать за ней бесконечно не будем
            Ev::Painted(id) => {
                if self.tab(id).is_some_and(|t| t.doc == t.nav) { self.show_page(id) } else { self.show_within(id, 1000) }
            }
            // Верим только открытой странице магазина, а номер берём из её адреса
            Ev::Store(id, install) if Some(id) == self.active => {
                let Some(ext) = self.shop().map(str::to_owned) else { return };
                if self.extensions.iter().any(|e| e.id == ext) {
                    self.focus_shell();
                    self.post(json!({"t": "remove", "id": ext}));
                } else if install {
                    self.fetch_pack(ext, false);
                }
            }
            Ev::Store(..) => {}
            Ev::Dark(id, key) => {
                if let Some(d) = self.tab_mut(id).and_then(|t| t.dark.as_mut()) {
                    d.1 = key;
                }
                self.sync_dark();
            }
            Ev::Down(say) => self.down_says(say),
            Ev::Crashed(id) => {
                let Some(t) = self.tab_mut(id) else { return };
                // Один раз открываем заново сами; если страница падает снова и снова, решать человеку
                let again = t.crashed.replace(Instant::now()).is_none_or(|at| at.elapsed() > Duration::from_secs(30));
                (t.loading, t.waiting, t.asleep) = (false, false, false);
                self.asks.retain(|a| a.tab != id);
                let Some(t) = self.tab(id) else { return };
                if let Some(v) = t.view.as_ref().filter(|_| again) {
                    let _ = unsafe { v.web.Reload() };
                }
                if self.active == Some(id) {
                    self.notice(if again { "Страница упала, открываю её заново" } else { "Страница снова упала. Обновить её можно клавишей F5" });
                }
                self.push = true;
            }
            // Новый интерфейс о прежних меню и окнах не знает
            Ev::ShellBack => {
                self.drop_bubble();
                self.finish_fade();
                self.holes.clear();
                self.cut();
            }
            Ev::Dead => {
                if !self.quit {
                    if self.reborn && self.born.elapsed() < Duration::from_secs(20) {
                        self.save();
                        fatal("Движок WebView2 не запускается: падает сразу после старта. Перезагрузи компьютер и попробуй снова");
                    }
                    (self.quit, self.again) = (true, true);
                }
            }
            Ev::Blocked(id) => {
                let n = self.ads.tidy(self.tab(id).and_then(|t| t.view.as_ref()).map(|v| &v.web), id);
                if self.active == Some(id) {
                    self.post(json!({"t": "blocked", "n": n}));
                }
            }
            Ev::QrReady => self.post(json!({"t": "qr"})),
            Ev::Card(id, data) => self.post(json!({"t": "card", "id": id, "data": data})),
            Ev::Shot(data, cut) => self.post(json!({"t": "shot", "data": data, "cut": cut})),
            Ev::Filled(id, host, true) => {
                if !self.active.and_then(|id| self.tab(id)).is_some_and(|t| t.private) {
                    self.otp.learn(&self.store, id, &host);
                }
                self.notice("Код вставлен");
                self.push = true;
            }
            Ev::Filled(id, _, false) => self.copy_code(id, "Поле для кода не нашлось, поэтому код скопирован"),
            Ev::Css(id, what) => {
                if self.dark_on()
                    && let Some(css) = self.styles.ask(id, &what, &self.bus)
                {
                    self.post_page(id, &css);
                }
            }
            Ev::Script(id, key) => {
                if let Some(t) = self.tab_mut(id) {
                    t.script = Some(key);
                }
                self.sync_scripts();
            }
        }
    }

    fn message(&mut self, m: &Value) {
        let id = m["id"].as_u64().unwrap_or(0);
        let arg = m["text"].as_str().unwrap_or("");
        let kind = m["t"].as_str().unwrap_or("");
        if !self.checks.is_empty() && matches!(kind, "select" | "close" | "move" | "new" | "open" | "page" | "act" | "tab" | "quit") {
            self.later.push(Later::Say(m.clone()));
            return;
        }
        if matches!(kind, "select" | "close" | "new" | "open" | "page" | "ext_off" | "ext_remove" | "ext_update" | "bubble_close" | "quit") {
            self.close_bubble();
        }
        if matches!(kind, "select" | "close" | "move" | "new" | "open" | "page" | "act" | "tab") {
            self.finish_closing();
        }
        // Коды под замком: сначала PIN или отпечаток, потом та же просьба ещё раз
        let shut = match kind {
            "otp" | "otp_copy" | "otp_fill" | "otp_edit" | "otp_remove" | "otp_save" => !self.otp.open() && !self.otp.is_empty(),
            "otp_lock" | "pass_show" | "pass_copy" | "pass_save" => !self.otp.verified(),
            "pass_fill" => !self.otp.open(),
            _ => false,
        };
        if shut {
            if m["again"] == true {
                self.post(json!({"t": "otp_shut"}));
            } else {
                self.otp.ask(hwnd(&self.window), m.clone(), &self.bus, in_background());
            }
            return;
        }
        match kind {
            "otp" => self.show_codes(m["again"] != true),
            "otp_copy" => self.copy_code(id, "Код скопирован"),
            "otp_fill" => {
                let page = self.active.and_then(|id| self.tab(id)).filter(|t| !t.inner()).and_then(|t| Some((t.view.as_ref()?, input::host(&t.url))));
                if let (Some((v, host)), Some(code)) = (page, self.otp.code(id)) {
                    let _ = webview::fill(&v.web, id, &code, host, &self.bus);
                }
            }
            "otp_scan" => {
                if let Some(t) = self.active.and_then(|id| self.tab(id)).filter(|t| !t.inner())
                    && let Some(v) = &t.view
                {
                    let from = if t.private || !otp::safe(&t.url) { String::new() } else { input::host(&t.url).to_owned() };
                    if webview::shot(&v.web, Value::Null, &self.bus).is_err() {
                        self.notice("Не получилось снять страницу");
                    }
                    self.otp_from = from;
                }
            }
            "qr_lib" => {
                if let Some(s) = &self.shell_ctl {
                    let bus = self.bus.clone();
                    let _ = webview::run_script(&s.web, include_str!("../vendor/jsqr.js"), move || bus.send(Ev::QrReady));
                }
            }
            "otp_add" => {
                let (page, text) = (m["page"] == true, |k: &str| m[k].as_str().unwrap_or(""));
                match self.otp.add(&self.store, arg, text("issuer"), text("name"), if page { &self.otp_from } else { "" }) {
                    Ok((said, one)) => {
                        self.notice(&said);
                        // Сайт сейчас попросит первый код: сразу его и показываем
                        if page && one.is_some() && self.otp.open() {
                            self.show_codes(true);
                        }
                    }
                    Err(e) => self.notice(&e),
                }
                self.push = true;
            }
            "otp_edit" | "otp_remove" => {
                let done = if kind == "otp_edit" { self.otp.edit(&self.store, id, m["issuer"].as_str().unwrap_or(""), m["name"].as_str().unwrap_or("")) } else { self.otp.remove(&self.store, id) };
                if let Err(e) = done {
                    self.notice(&e);
                }
                self.push = true;
            }
            "otp_lock" => {
                self.otp.set_lock(&self.store, m["on"] == true);
                self.push = true;
            }
            "otp_save" => {
                if self.otp.is_empty() {
                    self.notice("Сохранять пока нечего");
                    return;
                }
                let path = if in_background() { Some(arg.to_owned()) } else { profile::pick_save(hwnd(&self.window), "Куда сохранить копию кодов", "Коды входа.lumi", "lumi") };
                let Some(path) = path else { return };
                let done = self.otp.export(m["password"].as_str().unwrap_or("")).and_then(|file| std::fs::write(&path, file).map_err(|e| format!("Копия не сохранилась: {e}")));
                match done {
                    Ok(()) => {
                        self.otp.exported(&self.store);
                        self.notice("Копия сохранена. Держи её не только на этом компьютере");
                    }
                    Err(e) => self.notice(&e),
                }
                self.push = true;
            }
            "otp_load" => {
                match self.otp.import(&self.store, arg, m["password"].as_str().unwrap_or("")) {
                    Ok(0) => self.notice("Все коды из копии уже есть"),
                    Ok(n) => self.notice(&format!("Возвращено кодов: {n}")),
                    Err(e) => self.notice(&e),
                }
                self.push = true;
            }
            "ready" => {
                self.push = true;
                self.marks_new = true;
                self.show_downs(false, None);
                self.read_rights();
                self.window.set_visible(true);
                if let Some(v) = &self.shell_ctl {
                    let _ = unsafe { v.ctl.SetIsVisible(true) };
                }
                if !in_background() {
                    self.window.set_focus();
                }
                if self.active.is_none() {
                    self.focus_field("find");
                }
            }
            "select" => self.activate(id),
            "close" => self.close(id),
            // Интерфейс сказал, где кнопка загрузок и какого цвета тема
            "fly" => {
                let n = |k: &str| m[k].as_f64().unwrap_or(0.0);
                let k = self.window.scale_factor();
                let rgb = |k: &str| [0, 1, 2].map(|i| m[k][i].as_u64().unwrap_or(128) as u8);
                if let Some(from) = self.fly_from.take() {
                    self.fly = Fly::new(hwnd(&self.window), BUBBLE_CLASS, from, (n("x") * k, n("y") * k), k, [rgb("back"), rgb("ink")]);
                }
            }
            "move" => {
                let to = m["to"].as_u64().unwrap_or(0) as usize;
                if let Some(from) = self.tabs.iter().position(|t| t.id == id) {
                    let t = self.tabs.remove(from);
                    // Закреплённые и обычные вкладки не перемешиваются
                    let pins = self.pins();
                    let to = if t.pinned { to.min(pins) } else { to.clamp(pins, self.tabs.len()) };
                    self.tabs.insert(to, t);
                    self.push = true;
                    self.touch();
                }
            }
            "new" => self.shortcut(Shortcut::NewTab),
            "tab" => self.tab_action(id, arg),
            "play" => {
                let (bus, value) = (self.bus.clone(), m["v"].as_f64().unwrap_or(0.).clamp(0., 1.));
                if let Some(t) = self.tab_mut(id).filter(|t| !t.asleep) {
                    if arg == "volume" && t.loud != value {
                        t.loud = value;
                    }
                    if let Some(v) = &t.view {
                        webview::play(&v.web, id, arg, value, &bus);
                    }
                    self.push |= arg == "volume";
                }
            }
            "art" => self.fetch_art(arg),
            "open" => self.open(arg, m["new"] != true),
            "query" => {
                let hits: Vec<Value> = self.store.search(arg, 6).into_iter().map(|(url, title)| json!({"url": url, "title": title})).collect();
                self.post(json!({"t": "results", "n": m["n"], "url": input::as_url(arg.trim()), "history": hits}));
            }
            // Место меню, подсказок или сообщения; нулевая высота — уходит
            "hole" => {
                let rect = ["x", "y", "w", "h"].map(|k| m[k].as_f64().unwrap_or(0.0));
                let since = if self.motion() { Instant::now() } else { Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now) };
                match self.holes.iter_mut().find(|h| h.key == arg && !h.closing) {
                    Some(h) if rect[3] > 0.0 => h.rect = rect,
                    Some(h) => (h.closing, h.since) = (true, since),
                    None if rect[3] > 0.0 => self.holes.push(Hole { key: arg.into(), rect, since, closing: false }),
                    None => {}
                }
                self.cut();
            }
            // Интерфейс нарисовал страницу браузера под прежней
            "drawn" => {
                if self.veil.is_some() {
                    self.veil = Some(Instant::now());
                }
            }
            // Интерфейс решил, где стоять всплывающему окну
            "bubble_at" => self.place_bubble(["x", "y", "w", "h"].map(|k| m[k].as_f64().unwrap_or(0.0))),
            "unfocus" => self.focus(),
            "page" => self.open_inner(arg),
            "pair" => self.pair(id, arg == "left", m["with"].as_u64()),
            "unpair" => self.unpair(id),
            "desk" => match arg {
                "toggle" => self.open_desk(),
                "spots" => {
                    for s in m["list"].as_array().into_iter().flatten() {
                        let at = s[1].as_f64().zip(s[2].as_f64()).map(|(x, y)| (x.clamp(-1e5, 1e5), y.clamp(-1e5, 1e5)));
                        if let Some(t) = s[0].as_u64().and_then(|id| self.tab_mut(id)) {
                            t.spot = at;
                        }
                    }
                    self.touch();
                }
                "on" => self.desk_opened(),
                "live" => self.set_live(m["list"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).collect()),
                "seen" => {
                    if let (Some(l), Some(n)) = (self.live.iter().find(|l| l.id == id), m["n"].as_i64()) {
                        l.seen(n);
                    }
                }
                "off" => self.activate(if self.tab(id).is_some() { id } else { self.active.unwrap_or(0) }),
                "snap" if self.snapped.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) => self.snap(),
                _ => {}
            },
            "part" => {
                if let (Some(a), Some(_), Some(v)) = (self.active, self.beside, m["v"].as_f64())
                    && let Some(p) = self.pairs.iter_mut().find(|p| p.has(a))
                {
                    p.part = v.clamp(0.2, 0.8);
                    self.layout();
                    self.touch();
                }
            }
            "dark" => {
                let value = if self.dark_on() { "off" } else { "on" };
                self.message(&json!({"t": "set", "key": "dark", "value": value}));
            }
            // Не затемнять этот сайт (`on`) или снова затемнять
            "dark_site" if !arg.is_empty() => {
                let private = m["private"] == true;
                self.lit.retain(|h| private && m["on"] == true || h != arg);
                self.lit_private.retain(|h| h != arg);
                if m["on"] == true {
                    if private { &mut self.lit_private } else { &mut self.lit }.push(arg.to_owned());
                }
                if !private || m["on"] != true {
                    let _ = self.store.set("lit", &json!(self.lit).to_string());
                }
                self.sync_dark();
                self.push = true;
            }
            // Разрешить рекламу на этом сайте (`on`) или снова блокировать. Уже загруженное меняется только с обновлением страницы
            "let_in" => {
                if let Some(h) = self.held.take_if(|h| h.n == id) {
                    self.forgive(h);
                }
            }
            "ads_site" if !arg.is_empty() => {
                let private = m["private"] == true;
                self.ads.allow(arg, m["on"] == true, private);
                self.reset_ads();
                if !private || m["on"] != true {
                    let _ = self.store.set("ads_free", &json!(self.ads.free()).to_string());
                }
                if self.active.and_then(|id| self.tab(id)).is_some_and(|t| !t.inner() && input::host(&t.url) == arg) {
                    self.shortcut(Shortcut::Reload);
                }
                self.push = true;
            }
            "ads_update" => {
                self.ads.update(&self.bus, true);
                self.push = true;
            }
            "set" => {
                let was = self.dark_on();
                if self.settings.set(m["key"].as_str().unwrap_or(""), m["value"].clone()) {
                    let _ = self.store.set("settings", &self.settings.json().to_string());
                    self.apply_settings();
                    if !was && self.dark_on() && self.extensions.iter().any(|e| e.enabled && e.name.contains("Dark Reader")) {
                        self.notice("Расширение Dark Reader тоже включено. Выключи его, чтобы страницы не красились дважды");
                    }
                    if m["key"] == "ads" {
                        self.ads.turn(self.settings.on("ads"), &self.bus, !in_background());
                        for t in &self.tabs {
                            if let Some(v) = &t.view {
                                self.ads.rewatch(&v.web, t.id);
                            }
                        }
                        self.reset_ads();
                        // Включают и выключают ради открытой страницы: показываем её заново
                        if self.active.and_then(|id| self.tab(id)).is_some_and(|t| !t.inner() && t.view.is_some()) {
                            self.shortcut(Shortcut::Reload);
                        }
                    }
                    if m["key"] == "cookies" {
                        self.ads.calm(self.settings.on("cookies"), &self.bus, !in_background());
                    }
                    if m["key"] == "skips" {
                        for id in self.tabs.iter().map(|t| t.id).collect::<Vec<_>>() {
                            self.watch_clip(id);
                        }
                    }
                    if m["key"] == "bar" {
                        self.layout();
                    }
                    self.push = true;
                }
            }
            "history" => {
                let rows: Vec<Value> = self
                    .store
                    .recent(arg, 300)
                    .into_iter()
                    .map(|[url, title, at]| json!({"url": url, "title": title, "at": at.parse::<u64>().unwrap_or(0)}))
                    .collect();
                self.post(json!({"t": "history", "n": m["n"], "rows": rows}));
            }
            "forget" => self.store.forget(Some(arg)),
            "clear" => {
                if arg == "history" {
                    self.store.forget(None);
                    // Частые сайты — часть истории: из порядка плиток убираем и их
                    let own: Vec<Value> = self.tiles().into_iter().filter(|k| k.as_str().is_some_and(|k| k.starts_with("folder:") || self.store.is_bookmark(k))).collect();
                    let _ = self.store.set("tiles", &Value::from(own).to_string());
                    self.closed.clear();
                    self.downs.forget(None);
                    self.downs_changed();
                    self.touch();
                    self.push = true;
                    self.notice("История удалена");
                } else if let Some(s) = &self.shell_ctl {
                    let _ = profile::clear(&s.web, arg == "sites", &self.bus);
                }
            }
            // Недавно закрытая вкладка со стартового экрана
            "again" => {
                if let Some(i) = self.closed.iter().rposition(|t| t.url == arg) {
                    let t = self.closed.remove(i);
                    self.open(&t.url, m["new"] != true);
                }
            }
            // Порядок плиток стартового экрана: адреса закладок, "folder:имя" и сайты
            "tiles" => {
                let _ = self.store.set("tiles", &m["list"].to_string());
                self.push = true;
            }
            "hide" => {
                self.store.hide(arg, m["on"] == true);
                self.push = true;
            }
            "unmark" => {
                self.store.unmark(arg);
                self.marks_changed();
            }
            // Новая закладка, другое название, другая папка или место в списке
            "mark" => {
                let [title, icon, folder, before] = ["title", "icon", "folder", "before"].map(|k| m[k].as_str().unwrap_or(""));
                if !arg.is_empty() && self.store.put_bookmark([arg, title, icon, folder], before).is_ok() {
                    self.marks_changed();
                }
            }
            "folder" => {
                let name = m["name"].as_str().unwrap_or("").trim();
                if self.store.change_folder(arg, name).is_err() {
                    self.notice("Такая папка уже есть");
                } else if !name.is_empty() {
                    // Переименованная папка остаётся на своём месте среди плиток
                    let (old, new) = (format!("folder:{arg}"), format!("folder:{name}"));
                    let list: Vec<Value> = self.tiles().into_iter().map(|k| if k == old.as_str() { new.as_str().into() } else { k }).collect();
                    let _ = self.store.set("tiles", &Value::from(list).to_string());
                }
                self.marks_changed();
            }
            "ext_add" => {
                // В проверках папку передаёт сам тест: окно выбора там открывать некому
                let dir = if in_background() { Some(arg.to_owned()) } else { profile::pick_folder(hwnd(&self.window), "Папка с расширением (в ней лежит manifest.json)") };
                if let (Some(dir), Some(s)) = (dir, &self.shell_ctl)
                    && let Err(e) = profile::add_extension(&s.web, dir, &self.bus)
                {
                    self.notice(&format!("Расширение не установилось: {}", e.message()));
                }
            }
            "ext_on" | "ext_off" | "ext_remove" => {
                let enable = match m["t"].as_str() { Some("ext_on") => Some(true), Some("ext_off") => Some(false), _ => None };
                if enable != Some(true) {
                    // Страницы выключенного расширения больше не откроются
                    let own = format!("chrome-extension://{arg}/");
                    let ids: Vec<u64> = self.tabs.iter().filter(|t| t.url.starts_with(&own)).map(|t| t.id).collect();
                    ids.into_iter().for_each(|id| self.close(id));
                }
                if enable.is_none() {
                    self.removing = Some(arg.into());
                }
                if let Some(s) = &self.shell_ctl {
                    let _ = profile::change_extension(&s.web, arg.into(), enable, &self.bus);
                }
            }
            // Что ставить, решает адрес открытой страницы, а не сообщение
            "store_get" => {
                if let Some(id) = self.shop().map(str::to_owned) {
                    self.fetch_pack(id, false);
                }
            }
            "ext_update" => {
                if self.from_store(arg) {
                    self.fetch_pack(arg.into(), true);
                }
            }
            "store_add" => {
                if let Some(p) = self.offer.take_if(|p| p.id == arg)
                    && let Some(s) = &self.shell_ctl
                {
                    if let Err(e) = profile::add_extension(&s.web, p.dir.to_string_lossy().into_owned(), &self.bus) {
                        self.notice(&format!("Расширение не установилось: {}", e.message()));
                    }
                    self.adding = Some(p);
                }
            }
            "ext_open" => {
                // Страницу берём из manifest.json, а не из сообщения
                let page = self.store.extension_dir(arg).map(|d| profile::manifest(&d)[if m["options"] == true { "options" } else { "popup" }].as_str().unwrap_or("").to_owned());
                if let Some(page) = page.filter(|p| !p.is_empty()) {
                    if m["options"] != true {
                        self.bubble_edge = m["edge"].as_str().unwrap_or("").to_owned();
                        self.open_bubble(arg.to_owned(), page.trim_start_matches('/').to_owned());
                        return;
                    }
                    let id = self.add_tab(format!("chrome-extension://{arg}/{}", page.trim_start_matches('/')), None, self.active);
                    self.activate(id);
                }
            }
            "downloads_dir" => {
                // В проверках папку передаёт сам тест
                if let Some(dir) = if in_background() { Some(arg.to_owned()) } else { profile::pick_folder(hwnd(&self.window), "Куда сохранять загрузки") }
                    && let Some(s) = &self.shell_ctl
                {
                    let _ = profile::set_downloads(&s.web, &dir);
                    for v in self.tabs.iter().filter(|t| t.private).filter_map(|t| t.view.as_ref()) {
                        let _ = profile::set_downloads(&v.web, &dir);
                    }
                    self.push = true;
                }
            }
            "act" => {
                match arg {
                    "back" => self.shortcut(Shortcut::Back),
                    "forward" => self.shortcut(Shortcut::Forward),
                    "reload" => self.shortcut(Shortcut::Reload),
                    "stop" => {
                        if let Some(w) = self.active_web() {
                            unsafe { let _ = w.Stop(); }
                        }
                    }
                    "reopen" => self.shortcut(Shortcut::ReopenTab),
                    "private" => self.shortcut(Shortcut::Private),
                    "closetab" => self.shortcut(Shortcut::CloseTab),
                    "fullscreen" => self.shortcut(Shortcut::Fullscreen),
                    "bookmark" => self.shortcut(Shortcut::Bookmark),
                    "tools" => self.shortcut(Shortcut::Tools(What::Open)),
                    "find" => self.shortcut(Shortcut::Find),
                    "pip" => self.float_video(),
                    "grab" => self.grab_text(m["color"].as_str().unwrap_or("")),
                    "downloads" => self.shortcut(Shortcut::Downloads),
                    _ => {}
                }
            }
            "look" => {
                self.look = m["look"].clone();
                self.cut();
                for l in self.tabs.iter().filter_map(|t| t.tools.as_ref()).filter(|t| t.ready).filter_map(|t| t.link.as_ref()) {
                    l.look(&self.look);
                }
            }
            "drag" => { let _ = self.window.drag_window(); }
            "resize" => {
                let _ = self.window.drag_resize_window(side(arg));
            }
            "min" => self.window.set_minimized(true),
            "max" => self.window.set_maximized(!self.window.is_maximized()),
            "quit" => self.begin_quit(m["sure"] == true),
            "down" => self.down_action(id, arg),
            "ask" if self.offers.iter().any(|o| o.n == id) => {
                let i = self.offers.iter().position(|o| o.n == id).unwrap_or(0);
                let o = self.offers.remove(i);
                if m["never"] == true {
                    self.passes.set_never(&self.store, &o.typed.site, true);
                } else if m["yes"] == true {
                    let done = self.passes.keep(&self.store, &o.typed.site, m["value"].as_str().unwrap_or(&o.typed.user), &o.typed.password);
                    self.notice(&done.map_or_else(|e| e, |_| "Пароль сохранён".into()));
                }
                self.push = true;
                self.focus();
            }
            "pass_fill" => {
                let page = self.active.and_then(|id| self.tab(id)).filter(|t| !t.inner() && otp::safe(&t.url)).and_then(|t| Some((t.view.as_ref()?, input::host(&t.url).to_lowercase())));
                if let (Some((v, host)), Some(p)) = (page, self.passes.get(id))
                    && p.site == host
                {
                    let _ = webview::login(&v.web, &p.user, &p.password, &host, &self.bus);
                    self.focus();
                }
            }
            "tr" => {
                if let Some(to) = m["to"].as_str() && self.settings.set("translate", to.into()) {
                    let _ = self.store.set("settings", &self.settings.json().to_string());
                    self.translate(Some(to));
                }
            }
            "read" => self.text_read(arg, false),
            "read_lib" => {
                let pack = webview::base64;
                self.post(json!({"t": "read_lib", "parts": [
                    include_str!("../vendor/ocr/core.js"),
                    pack(include_bytes!("../vendor/ocr/core.wasm.gz")),
                    pack(include_bytes!("../vendor/ocr/rus.gz")),
                    pack(include_bytes!("../vendor/ocr/eng.gz")),
                    pack(include_bytes!("../vendor/ocr/ukr.gz")),
                ]}));
            }
            "copy" => self.copy_text(arg),
            "copy_link" => {
                let Some(url) = self.active.and_then(|id| self.tab(id)).filter(|t| !t.inner()).map(|t| t.url.clone()) else { return };
                let done = if in_background() { self.post(json!({"t": "copied", "text": url})); true } else { otp::copy(hwnd(&self.window), &url, false) };
                if done { self.post(json!({"t": "linked"})) } else { self.notice("Буфер обмена занят другой программой, попробуй ещё раз") }
            }
            "pic_copy" => {
                let (png, dib) = (otp::unbase64(arg).unwrap_or_default(), otp::unbase64(m["dib"].as_str().unwrap_or("")).unwrap_or_default());
                let done = if in_background() { self.post(json!({"t": "copied", "png": png.len(), "dib": dib.len()})); true } else { otp::copy_picture(hwnd(&self.window), &png, &dib) };
                self.notice(if done { "Картинка скопирована" } else { "Буфер обмена занят другой программой, попробуй ещё раз" });
            }
            "pic_save" => {
                let dir = self.shell_ctl.as_ref().map_or(String::new(), |s| profile::downloads(&s.web));
                // Имя собирает интерфейс из даты: ничего, кроме цифр и чёрточек, в нём быть не должно
                let when: String = m["when"].as_str().unwrap_or("").chars().filter(|c| c.is_ascii_digit() || "- ".contains(*c)).collect();
                let path = (1..100).map(|n| Path::new(&dir).join(if n > 1 { format!("Lumi {when} ({n}).png") } else { format!("Lumi {when}.png") })).find(|p| !p.exists());
                let done = !dir.is_empty() && otp::unbase64(arg).zip(path).is_some_and(|(png, path)| std::fs::write(path, png).is_ok());
                self.notice(if done { "Картинка сохранена в папку загрузок" } else { "Картинка не сохранилась: папка загрузок недоступна" });
            }
            "tr_text" => {
                let to = m["to"].as_str().filter(|to| self.settings.set("translate", (*to).into()));
                if to.is_some() {
                    let _ = self.store.set("settings", &self.settings.json().to_string());
                }
                self.translate_text(m["text"].as_str().unwrap_or(""), to);
            }
            "tr_copy" => self.copy_text(&self.translated),
            "tr_site" => {
                let some: String = self.phrase.chars().take(1500).collect();
                let id = self.add_tab(format!("https://translate.google.com/?sl=auto&tl={}&op=translate&text={}", self.settings.str("translate"), translate::escape(&some)), None, self.active);
                self.activate(id);
            }
            "pass_show" => {
                if let Some(p) = self.passes.get(id) {
                    self.post(json!({"t": "pass", "id": id, "password": p.password}));
                }
            }
            "pass_copy" => {
                let Some(p) = self.passes.get(id) else { return };
                let done = if in_background() { self.post(json!({"t": "copied", "text": p.password})); true } else { otp::copy(hwnd(&self.window), &p.password, true) };
                self.notice(if done { "Пароль скопирован" } else { "Буфер обмена занят другой программой, попробуй ещё раз" });
            }
            "pass_remove" => {
                if let Err(e) = self.passes.remove(&self.store, id) {
                    self.notice(&e);
                }
                self.push = true;
            }
            "pass_free" => {
                self.passes.set_never(&self.store, arg, false);
                self.push = true;
            }
            "pass_add" => {
                let field = |k: &str| m[k].as_str().unwrap_or("");
                match self.passes.keep(&self.store, input::host(arg.trim()), field("user"), field("password")) {
                    Ok(true) => self.notice("Пароль сохранён"),
                    Ok(false) => self.notice("Такой пароль уже есть"),
                    Err(e) => self.notice(&e),
                }
                self.push = true;
            }
            "pass_csv" | "pass_load" => {
                let done = if kind == "pass_csv" { self.passes.import_csv(&self.store, arg) } else { self.passes.import(&self.store, arg, m["password"].as_str().unwrap_or("")) };
                match done {
                    Ok(0) => self.notice("Все пароли из файла уже есть"),
                    Ok(n) if kind == "pass_csv" => self.notice(&format!("Перенесено паролей: {n}. Теперь удали тот файл")),
                    Ok(n) => self.notice(&format!("Возвращено паролей: {n}")),
                    Err(e) => self.notice(&e),
                }
                self.push = true;
            }
            "pass_save" => {
                let path = if in_background() { Some(arg.to_owned()) } else { profile::pick_save(hwnd(&self.window), "Куда сохранить копию паролей", "Пароли.lumi", "lumi") };
                let Some(path) = path else { return };
                let done = self.passes.export(m["password"].as_str().unwrap_or("")).and_then(|file| std::fs::write(&path, file).map_err(|e| format!("Копия не сохранилась: {e}")));
                self.notice(&done.map_or_else(|e| e, |()| "Копия сохранена. Держи её не только на этом компьютере".into()));
            }
            "ask" if self.drafts.iter().any(|d| d.0 == id) => {
                let i = self.drafts.iter().position(|d| d.0 == id).unwrap_or(0);
                let (_, tab, quit) = self.drafts.remove(i);
                self.push = true;
                match (m["yes"] == true, quit) {
                    (true, true) => self.quit_clean(),
                    (true, false) => self.close_sure(tab),
                    _ => self.focus(),
                }
            }
            "ask" => {
                if let Some(i) = self.asks.iter().position(|a| a.n == id) {
                    let a = self.asks.remove(i);
                    let field = |k: &str| m[k].as_str().unwrap_or("").to_owned();
                    if m["hush"] == true && let Some(t) = self.tab_mut(a.tab) {
                        t.hush = true;
                    }
                    a.answer(Answer { yes: m["yes"] == true, keep: m["keep"] == true, text: field("value"), password: field("password") });
                    self.push = true;
                    self.focus();
                    self.read_rights();
                }
            }
            "right" => {
                if let Some(s) = &self.shell_ctl {
                    let _ = asks::forget(&s.web, m["kind"].as_i64().unwrap_or(0) as i32, arg, &self.bus);
                }
            }
            "find" => self.find(arg, m["go"].as_str().unwrap_or("")),
            "zoom" => self.zoom(match arg { "in" => 1, "out" => -1, _ => 0 }),
            // Выбрать браузер по умолчанию может только сам человек, в окне Windows
            "home" => {
                if in_background() {
                    self.post(json!({"t": "ran", "path": "ms-settings:defaultapps"}));
                } else if let Err(e) = std::env::current_exe().map_err(|e| e.to_string()).and_then(|me| home::register(&me, "Software").map_err(|e| e.message())) {
                    self.notice(&format!("Windows не приняла Lumi в список браузеров: {e}"));
                } else {
                    down::open("ms-settings:defaultapps?registeredAppUser=Lumi".into(), false);
                }
            }
            "update" if arg == "go" => self.renew(),
            "update" => self.look_update(true),
            _ => {}
        }
    }

    /// Отдаёт интерфейсу коды: `open` — открыть окошко, иначе обновить открытое
    fn show_codes(&self, open: bool) {
        let url = self.active.and_then(|id| self.tab(id)).filter(|t| !t.inner()).map_or("", |t| &t.url);
        if open {
            self.focus_shell();
        }
        self.post(json!({"t": "otp", "open": open, "list": self.otp.codes(url), "logins": self.passes.here(url)}));
    }

    fn copy_code(&self, id: u64, said: &str) {
        let Some(code) = self.otp.code(id) else { return };
        // Проверки не трогают буфер обмена того, кто работает за компьютером
        let done = if in_background() { self.post(json!({"t": "copied", "text": code})); true } else { otp::copy(hwnd(&self.window), &code, true) };
        self.notice(if done { said } else { "Буфер обмена занят другой программой, попробуй ещё раз" });
    }

    fn shortcut(&mut self, k: Shortcut) {
        if !self.checks.is_empty() {
            self.later.push(Later::Key(k));
            return;
        }
        // Esc и Ctrl+W относятся к всплывающему окну, пока оно открыто
        if self.close_bubble() && matches!(k, Shortcut::CloseTab | Shortcut::Escape) {
            self.focus();
            return;
        }
        self.finish_closing();
        if k == Shortcut::Escape && self.grab.is_some() {
            return self.ungrab();
        }
        match k {
            Shortcut::NewTab => {
                // Вторая пустая вкладка подряд ни к чему
                let blank = self.active.filter(|id| self.tab(*id).is_some_and(|t| t.blank() && !t.private));
                let id = blank.unwrap_or_else(|| self.add_tab(String::new(), None, None));
                self.activate(id);
            }
            Shortcut::Address => {
                self.set_fullscreen(false);
                self.focus_field("url");
            }
            Shortcut::CloseTab => {
                if let Some(id) = self.active {
                    self.close(id);
                }
            }
            Shortcut::ReopenTab => {
                if let Some(t) = self.closed.pop() {
                    let id = self.add_tab(t.url, None, None);
                    self.activate(id);
                }
            }
            Shortcut::Private => {
                let blank = self.active.filter(|id| self.tab(*id).is_some_and(|t| t.blank() && t.private));
                let id = blank.unwrap_or_else(|| self.add_tab(String::new(), None, None));
                if let Some(t) = self.tab_mut(id) {
                    t.private = true;
                }
                self.activate(id);
            }
            Shortcut::Cycle(d) => {
                if let Some(i) = self.index() {
                    let next = (i as isize + d).rem_euclid(self.tabs.len() as isize) as usize;
                    self.activate(self.tabs[next].id);
                }
            }
            Shortcut::Jump(n) => {
                // Ctrl+9 — последняя вкладка, как в других браузерах
                let t = if n == 8 { self.tabs.last() } else { self.tabs.get(n) };
                if let Some(id) = t.map(|t| t.id) {
                    self.activate(id);
                }
            }
            Shortcut::Reload | Shortcut::Back | Shortcut::Forward => {
                if let Some(w) = self.active_web() {
                    let _ = unsafe {
                        match k {
                            Shortcut::Reload => w.Reload(),
                            Shortcut::Back => w.GoBack(),
                            _ => w.GoForward(),
                        }
                    };
                }
            }
            Shortcut::Escape => {}
            Shortcut::Tools(What::Open) if self.tools().is_some_and(|t| t.roll.is_none_or(|r| !r.1)) => self.close_tools(),
            Shortcut::Tools(what) => self.open_tools(what),
            Shortcut::Fullscreen => self.set_fullscreen(!self.fullscreen),
            Shortcut::Find => {
                self.focus_shell();
                self.post(json!({"t": "find"}));
            }
            Shortcut::FindNext(on) => self.post(json!({"t": "find", "next": on})),
            Shortcut::Zoom(by) => self.zoom(by),
            Shortcut::Downloads => self.down_action(0, "list"),
            Shortcut::Settings => self.open_inner("settings"),
            Shortcut::History => self.open_inner("history"),
            Shortcut::Tasks => self.want_solo = true,
            Shortcut::Desk => self.open_desk(),
            Shortcut::Bookmarks => self.open_inner("bookmarks"),
            Shortcut::BookmarkBar => self.message(&json!({"t": "set", "key": "bar", "value": !self.settings.on("bar")})),
            Shortcut::Bookmark => {
                if let Some(id) = self.active {
                    self.toggle_mark(id);
                }
            }
        }
    }

    fn tiles(&self) -> Vec<Value> {
        self.store.get("tiles").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn toggle_mark(&mut self, id: u64) {
        let Some(t) = self.tab(id).filter(|t| !t.inner()) else { return };
        if self.store.is_bookmark(&t.url) {
            self.store.unmark(&t.url);
        } else {
            let _ = self.store.put_bookmark([&t.url, if t.title.is_empty() { &t.url } else { &t.title }, &t.icon, ""], "");
        }
        self.marks_changed();
    }

    /// Сколько вкладок закреплено; они всегда первые
    fn pins(&self) -> usize {
        self.tabs.iter().take_while(|t| t.pinned).count()
    }

    /// Меню вкладки
    fn tab_action(&mut self, id: u64, what: &str) {
        let Some(at) = self.tabs.iter().position(|t| t.id == id) else { return };
        let t = &mut self.tabs[at];
        match what {
            "right" => {
                let new = self.add_tab(String::new(), None, Some(id));
                self.follow(new, Some(id));
                self.activate(new);
            }
            "reload" => match &t.view {
                Some(v) => {
                    if t.asleep {
                        let _ = v.web.cast::<ICoreWebView2_3>().and_then(|w| unsafe { w.Resume() });
                        (t.asleep, t.seen) = (false, Instant::now());
                    }
                    let _ = unsafe { v.web.Reload() };
                }
                None => self.ensure_view(id),
            },
            "duplicate" if !t.inner() => {
                let (url, title, icon, muted) = (t.url.clone(), t.title.clone(), t.icon.clone(), t.muted);
                let new = self.add_tab(url, None, Some(id));
                self.follow(new, Some(id));
                if let Some(n) = self.tab_mut(new) {
                    (n.title, n.icon, n.muted) = (title, icon, muted);
                }
                self.activate(new);
            }
            "pin" if !t.inner() && !t.private => {
                let mut t = self.tabs.remove(at);
                t.pinned = !t.pinned;
                let pins = self.pins();
                self.tabs.insert(pins, t);
                self.touch();
            }
            "mute" if !t.inner() => {
                t.muted = !t.muted;
                if let Some(v) = &t.view {
                    let _ = v.web.cast::<ICoreWebView2_8>().and_then(|w| unsafe { w.SetIsMuted(t.muted) });
                }
            }
            "mark" => self.toggle_mark(id),
            "others" | "after" => {
                let from = if what == "after" { at + 1 } else { 0 };
                let ids: Vec<u64> = self.tabs[from..].iter().filter(|t| t.id != id && !t.pinned).map(|t| t.id).collect();
                if self.active.is_some_and(|a| ids.contains(&a)) {
                    self.activate(id);
                }
                ids.into_iter().for_each(|id| self.close_now(id));
            }
            _ => {}
        }
        self.push = true;
    }

    // ---- вкладки

    fn add_tab(&mut self, url: String, popup: Option<Popup>, after: Option<u64>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let tab = Tab {
            id,
            url,
            title: String::new(),
            icon: String::new(),
            loading: false,
            waiting: false,
            asleep: false,
            pinned: false,
            muted: false,
            sound: false,
            played: false,
            draft: false,
            loud: 1.,
            private: false,
            nav: 0,
            doc: 0,
            host: None,
            view: None,
            tools: None,
            script: None,
            dark: None,
            opened: false,
            clicked: None,
            popup,
            crashed: None,
            finder: None,
            opener: None,
            back: false,
            bare: false,
            clip: Default::default(),
            talks: 0,
            typed: None,
            named: Default::default(),
            hush: false,
            seen: Instant::now(),
            spot: None,
        };
        let at = after.and_then(|a| self.tabs.iter().position(|t| t.id == a)).map_or(self.tabs.len(), |i| i + 1).max(self.pins());
        self.tabs.insert(at, tab);
        self.push = true;
        self.touch();
        id
    }

    fn open(&mut self, what: &str, current: bool) {
        if what.trim().is_empty() {
            return;
        }
        let url = input::resolve(what, self.settings.str("engine"));
        match self.active.filter(|_| current) {
            Some(id) => {
                let Some(t) = self.tab_mut(id) else { return };
                if t.inner() {
                    t.title.clear();
                }
                t.url = url;
                if let Some(v) = &t.view {
                    let _ = unsafe { v.web.Navigate(&HSTRING::from(&t.url)) };
                }
                self.activate(id);
            }
            None => {
                let id = self.add_tab(url, None, None);
                self.follow(id, self.active);
                self.activate(id);
            }
        }
    }

    /// Открывает страницу самого браузера: "settings", "history" или "bookmarks"
    /// Вкладка, открытая из инкогнито, тоже инкогнито
    fn follow(&mut self, id: u64, from: Option<u64>) {
        let private = from.and_then(|f| self.tab(f)).is_some_and(|t| t.private);
        if let Some(t) = self.tab_mut(id) {
            t.private = private;
        }
    }

    fn open_inner(&mut self, page: &str) {
        let title = match page {
            "settings" => "Настройки",
            "history" => "История",
            "tasks" => return self.want_solo = true,
            "bookmarks" => "Закладки",
            "hello" => HELLO,
            _ => return,
        };
        let url = format!("{INNER}{page}");
        let same = self.tabs.iter().find(|t| t.url == url && t.inner()).map(|t| t.id);
        let id = same.or(self.active.filter(|id| self.tab(*id).is_some_and(|t| t.blank() && !t.private))).unwrap_or_else(|| self.add_tab(String::new(), None, self.active));
        if let Some(t) = self.tab_mut(id) {
            (t.url, t.title) = (url, title.into());
        }
        self.activate(id);
    }

    fn activate(&mut self, id: u64) {
        self.finish_closing();
        if self.tab(id).is_none() {
            return;
        }
        self.set_live(Vec::new());
        if std::mem::take(&mut self.desk) {
            self.desk_out = true;
        }
        self.snap_at = Some(Instant::now() + SNAP);
        if self.fullscreen && self.active != Some(id) {
            self.set_fullscreen(false);
        }
        if self.grab.is_some_and(|g| g.0 != id) {
            self.ungrab();
        }
        if self.active != Some(id) {
            self.close_bubble();
        }
        // Она уже на экране рядом с активной: меняется только то, чей адрес показан вверху
        if self.beside == Some(id) && self.active.is_some_and(|a| a != id && self.mate(a) == Some(id)) {
            if let Some(r) = self.reveal.as_ref().map(|r| r.tab) {
                self.show_page(r);
            }
            self.beside = self.active.replace(id);
            self.layout();
            self.push = true;
            self.touch();
            return self.focus();
        }
        let stays = self.stay.take() == Some(id);
        let old = self.beside.take();
        let before = self.active.replace(id);
        let now = self.mate(id);
        // Что было на экране и теперь уходит
        let was = match &self.reveal { None => [before, old], Some(_) if !self.joint => [None, old], Some(_) => [None, None] };
        let gone: Vec<u64> = was.into_iter().flatten().filter(|b| *b != id && Some(*b) != now).collect();
        if before != Some(id) {
            self.joint = now.is_some_and(|n| Some(n) != before && Some(n) != old);
            self.float_back(id);
            if let Some(n) = now {
                self.float_back(n);
            }
            for b in [before, old].into_iter().flatten().filter(|b| *b != id && Some(*b) != now) {
                self.left(b);
            }
            // Возвращаемся к той из двух, что стояла рядом с прежней: в уходящей паре главной становится она
            for c in [&mut self.cover, &mut self.below].into_iter().flatten() {
                if let (Some((h, m)), Some(t)) = (c.mate, c.tab)
                    && m == id
                {
                    if let Some(f) = self.fade.as_mut().filter(|f| f.host == c.host) {
                        f.host = h;
                    }
                    (c.mate, c.host, c.tab) = (Some((c.host, t)), h, Some(m));
                }
            }
        }
        // Новая вкладка ещё ничего не нарисовала, а у открытой раньше движок на миг показал бы старый кадр целиком.
        // Поэтому страница сначала рисуется за краем окна, а прежняя остаётся на экране
        let same = before == Some(id);
        // Поиск со стартового экрана открывается в той же вкладке, но страница в ней тоже новая
        let fresh = self.tab(id).is_some_and(|t| t.host.is_none());
        let hold = fresh || (!same && !stays && self.animate_sites());
        if !same {
            let hosts: Vec<(HWND, u64)> = gone.iter().filter_map(|b| Some((self.tab(*b)?.host?, *b))).collect();
            if let Some(&(host, tab)) = hosts.first() {
                // Уходит страница, которая сама ещё проявлялась: под ней видна предыдущая
                let under = self.cover.replace(Cover { host, tab: Some(tab), was: 0, view: None, tools: None, mate: hosts.get(1).copied() });
                if let Some(old) = std::mem::replace(&mut self.below, under) {
                    self.discard(old);
                }
            }
            self.reveal = None;
            self.veil = None;
        }
        for id in [Some(id), now].into_iter().flatten() {
            self.ensure_view(id);
            if self.tab(id).is_some_and(|t| t.asleep) {
                self.tell_dark(id, true);
            }
        }
        let host = self.tab(id).and_then(|t| t.host);
        if !same && self.cover.as_ref().is_some_and(|c| Some(c.host) == host) {
            // Вернулись раньше, чем прежняя страница ушла с экрана: проявляется обратно
            self.cover = self.below.take();
            if let Some(f) = self.fade.as_mut().filter(|f| !f.enter) {
                *f = Fade::new(f.host, true, f.now());
            }
        } else if !same && let Some(back) = self.below.take_if(|c| Some(c.host) == host) {
            // Вернулись на ту, что видна под проявляющейся: меняем их местами, картинка на экране та же
            let part = self.fade.as_ref().map_or(1.0, Fade::now);
            self.alpha(back.host, level(1.0 - part));
            let _ = unsafe { SetWindowPos(back.host, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) };
            if let Some(c) = &self.cover {
                self.alpha(c.host, 255);
            }
            self.fade = Some(Fade::new(back.host, true, 1.0 - part));
        } else if hold && host.is_some() {
            // Загрузка не помеха: некоторые сайты догружают рекламу минутами
            for v in [Some(id), now.filter(|_| self.joint)].into_iter().flatten().filter_map(|t| self.tab(t)?.view.as_ref()) {
                let _ = webview::animate_now(&v.web, "again");
            }
            let after = |ms| Instant::now() + Duration::from_millis(ms);
            self.reveal = Some(if fresh {
                Reveal { tab: id, uncover: after(800), force: after(1500), last: after(6000) }
            } else {
                Reveal { tab: id, uncover: after(SWITCH), force: after(SWITCH), last: after(SWITCH) }
            });
        } else if !same {
            match host {
                Some(_) if stays => {}
                Some(h) => self.enter(h),
                None => self.leave_cover(),
            }
        }
        let kept: Vec<Option<HWND>> = [&self.cover, &self.below].into_iter().flatten().flat_map(|c| [Some(c.host), c.mate.map(|m| m.0)]).collect();
        for t in &mut self.tabs {
            let on = t.id == id || Some(t.id) == now;
            if t.host.is_some() && !on && kept.contains(&t.host) {
                continue;
            }
            if on {
                (t.seen, t.asleep) = (Instant::now(), false);
            }
            unsafe {
                for v in t.views() {
                    let _ = v.ctl.SetIsVisible(on);
                }
                if let Some(h) = t.host {
                    if !on && IsWindowVisible(h).as_bool() {
                        t.seen = Instant::now();
                    }
                    let _ = ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE });
                }
            }
        }
        self.beside = now;
        self.layout();
        if stays {
            self.melt();
        }
        self.solid();
        self.push = true;
        self.touch();
        if self.tab(id).is_some_and(Tab::blank) { self.focus_field("find") } else { self.focus() }
    }

    // ---- стол

    /// Просит снимки того, что на экране, и зовёт интерфейс открыть стол; второй раз — вернуться к странице
    fn open_desk(&mut self) {
        if self.desk {
            return self.post(json!({"t": "desk", "go": "back"}));
        }
        self.finish_closing();
        self.close_bubble();
        self.ungrab();
        self.set_fullscreen(false);
        if let Some(r) = self.reveal.as_ref().map(|r| r.tab) {
            self.show_page(r);
        }
        self.settle();
        if self.push {
            self.push_state();
        }
        let ids: Vec<u64> = [self.active, self.beside].into_iter().flatten()
            .filter(|id| self.tab(*id).and_then(|t| t.view.as_ref()).is_some_and(|v| webview::card(&v.web, *id, &self.bus).is_ok()))
            .collect();
        self.post(json!({"t": "desk", "go": "open", "ids": ids}));
    }

    /// Снимки уже нарисованы под страницами: сами страницы уходят за край окна и там живут дальше
    fn desk_opened(&mut self) {
        if let Some(r) = self.reveal.as_ref().map(|r| r.tab) {
            self.show_page(r);
        }
        self.settle();
        (self.desk, self.desk_out, self.push) = (true, false, true);
        self.layout();
        self.focus_shell();
    }

    /// Какие карточки сейчас живые. Страница, которую не смотрят, на это время рисуется за краем окна
    fn set_live(&mut self, want: Vec<u64>) {
        let want: Vec<u64> = want.into_iter().filter(|_| self.desk).collect();
        for l in self.live.extract_if(.., |l| !want.contains(&l.id)).collect::<Vec<_>>() {
            self.behind(l.id, false);
        }
        for id in want {
            if self.live.iter().any(|l| l.id == id) {
                continue;
            }
            if let Some(Ok(l)) = self.tab(id).and_then(|t| t.view.as_ref()).map(|v| webview::Live::new(&v.web, id, &self.bus)) {
                self.behind(id, true);
                self.live.push(l);
            }
        }
    }

    fn behind(&self, id: u64, on: bool) {
        if self.active == Some(id) || self.beside == Some(id) {
            return;
        }
        let Some((t, host)) = self.tab(id).and_then(|t| Some((t, t.host?))) else { return };
        let (size, y) = (self.window.inner_size(), self.page_top());
        unsafe {
            if on {
                let _ = SetWindowPos(host, None, -4 * size.width as i32, y, size.width as i32, (size.height as i32 - y).max(1), SWP_NOACTIVATE | SWP_NOZORDER);
            }
            let _ = ShowWindow(host, if on { SW_SHOWNA } else { SW_HIDE });
            if let Some(v) = &t.view {
                let _ = v.ctl.SetIsVisible(on);
            }
        }
    }

    /// Запоминает, как выглядит открытая страница: когда она уйдёт с экрана, снять её уже не выйдет
    fn snap(&mut self) {
        self.snap_at = None;
        if self.desk || self.fullscreen || self.reveal.is_some() || self.fade.is_some() || self.window.is_minimized() {
            return;
        }
        self.snapped = Some(Instant::now());
        for id in [self.active, self.beside].into_iter().flatten() {
            if let Some(v) = self.tab(id).filter(|t| !t.waiting).and_then(|t| t.view.as_ref()) {
                let _ = webview::card(&v.web, id, &self.bus);
            }
        }
    }

    /// Со вкладки ушли: проверяем недописанное и отправляем видео в окошко
    fn left(&self, id: u64) {
        if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) {
            webview::draft(&v.web, id, &self.bus);
            if self.settings.on("float") {
                webview::float(&v.web, id, "go", &self.bus);
            }
        }
    }

    // ---- вкладки, которые сайты открывают сами

    /// Лишняя ли это вкладка: её открыли без щелчка или она ведёт не туда, куда вела ссылка под мышью
    fn stray(&self, opener: u64, url: &str, asked: bool) -> bool {
        let Some(t) = self.tab(opener).filter(|t| t.url.starts_with("http")) else { return false };
        if !self.settings.on("guard") || self.ads.allowed(&t.url, t.private) || self.pardons.iter().any(|(from, to)| from == input::host(&t.url) && to == input::host(url)) {
            return false;
        }
        // Ссылка под мышью открывается, даже если перед ней тем же щелчком подсунули что-то ещё
        if t.clicked.as_ref().is_some_and(|c| !c.0.is_empty() && c.1.elapsed() < Duration::from_secs(5) && same_site(url, &c.0)) {
            return false;
        }
        !asked || (url.starts_with("http") && !same_site(url, &t.url) && !welcome(url))
    }

    /// Отказываем сразу: пока ответа нет, страница стоит
    fn hold(&mut self, opener: u64, background: bool, url: String, popup: Popup) {
        let _ = unsafe { popup.args.SetHandled(true).and_then(|()| popup.deferral.Complete()) };
        self.held_last += 1;
        self.post(json!({"t": "stray", "n": self.held_last, "site": input::host(&url), "open": url.starts_with("http")}));
        self.held = Some(Held { n: self.held_last, opener, background, url, until: Instant::now() + Duration::from_secs(8) });
    }

    /// Вкладку всё-таки захотели: дальше этот сайт открывает её без вопросов
    fn forgive(&mut self, h: Held) {
        let Some(from) = self.tab(h.opener).map(|t| input::host(&t.url).to_owned()) else { return };
        self.pardons.push((from, input::host(&h.url).to_owned()));
        // Пустое окно сайт должен заполнить сам, поэтому здесь его только разрешаем
        if h.url.starts_with("http") {
            self.let_in(h.opener, h.background, h.url, None);
        }
    }

    fn let_in(&mut self, opener: u64, background: bool, url: String, popup: Option<Popup>) {
        self.close_bubble();
        let id = self.add_tab(url, popup, Some(opener).filter(|o| *o > 0));
        self.follow(id, Some(opener));
        if let Some(t) = self.tab_mut(id) {
            (t.opener, t.bare) = (Some(opener), true);
        }
        if background { self.ensure_view(id) } else { self.activate(id) }
    }

    // ---- две страницы рядом

    fn mate(&self, id: u64) -> Option<u64> {
        let p = self.pairs.iter().find(|p| p.has(id))?;
        let other = if p.left == id { p.right } else { p.left };
        self.tab(other).filter(|t| !t.inner()).map(|t| t.id)
    }

    /// Ставит вкладку слева или справа от открытой; если это она сама — рядом с той, что смотрели перед ней
    fn pair(&mut self, id: u64, left: bool, with: Option<u64>) {
        self.finish_closing();
        let site = |t: &&Tab| !t.inner() && !t.blank();
        let Some(active) = self.active else { return };
        let other = if with.is_some() {
            with.filter(|w| *w != id)
        } else if id == active {
            self.tabs.iter().filter(site).filter(|t| t.id != id).max_by_key(|t| (self.beside == Some(t.id), t.seen)).map(|t| t.id)
        } else {
            Some(active)
        };
        let Some(other) = other.filter(|o| [id, *o].iter().all(|i| self.tab(*i).is_some_and(|t| site(&t)))) else {
            return self.notice("Рядом встают две вкладки с сайтами");
        };
        let (l, r) = if left { (id, other) } else { (other, id) };
        if let Some(p) = self.pairs.iter_mut().find(|p| p.has(id) && p.has(other)) {
            if p.left != l {
                (p.left, p.right, p.part) = (l, r, 1.0 - p.part);
            }
            self.layout();
            self.push = true;
            return self.touch();
        }
        for one in [id, other] {
            self.unpair(one);
        }
        self.settle();
        self.uncover();
        self.pairs.retain(|p| !p.has(id) && !p.has(other));
        self.pairs.push(Pair { left: l, right: r, part: 0.5 });
        // В полосе они тоже становятся соседними
        if let (Some(a), Some(b)) = (self.tabs.iter().position(|t| t.id == id), self.tab(other).map(|t| t.pinned))
            && self.tabs[a].pinned == b
        {
            let t = self.tabs.remove(a);
            let at = self.tabs.iter().position(|t| t.id == other).unwrap_or(0) + usize::from(!left);
            self.tabs.insert(at, t);
        }
        self.activate(if id == active { other } else { id });
    }

    /// Разводит вкладки: открытая остаётся на весь экран
    fn unpair(&mut self, id: u64) {
        let Some(i) = self.pairs.iter().position(|p| p.has(id)) else { return };
        let p = self.pairs.remove(i);
        (self.push, self.joint) = (true, self.joint && self.beside.is_none_or(|b| !p.has(b)));
        self.touch();
        let Some(b) = self.beside.take_if(|b| p.has(*b)) else { return };
        self.left(b);
        let Some(host) = self.tab(b).and_then(|t| t.host) else { return self.layout() };
        let went = Cover { host, tab: Some(b), was: 0, view: None, tools: None, mate: None };
        if self.reveal.is_some() {
            self.discard(went);
            self.layout();
        } else {
            self.settle();
            self.uncover();
            self.cover = Some(went);
            self.layout();
            self.melt();
        }
    }

    /// Прежняя страница растворяется поверх той, что уже стоит на своём месте
    fn melt(&mut self) {
        if let Some(c) = &self.cover {
            let _ = unsafe { SetWindowPos(c.host, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) };
        }
        self.dissolve();
    }

    /// Прозрачность страницы и той, что появляется или уходит вместе с ней
    fn alpha(&self, host: HWND, a: u8) {
        set_alpha(host, a);
        let gone = [&self.cover, &self.below].into_iter().flatten().find(|c| c.host == host);
        let mate = match gone {
            Some(c) => c.mate.map(|m| m.0),
            None => self.twin(host),
        };
        if let Some(m) = mate {
            set_alpha(m, a);
        }
    }

    /// Страница, которая проявляется вместе с этой
    fn twin(&self, host: HWND) -> Option<HWND> {
        let id = self.tabs.iter().find(|t| t.host == Some(host)).filter(|_| self.joint)?.id;
        self.tab(self.mate(id)?)?.host
    }

    /// Открытые страницы, которые уже не проявляются, не должны остаться полупрозрачными: проявление могли прервать
    fn solid(&self) {
        let fading = self.fade.as_ref().map(|f| f.host);
        let twin = fading.and_then(|h| self.twin(h));
        for host in [self.active, self.beside].into_iter().flatten().filter_map(|id| self.tab(id)?.host) {
            if Some(host) != fading && Some(host) != twin {
                set_alpha(host, 255);
            }
        }
    }

    /// Страницы на экране: вкладка, левый край и ширина
    fn places(&self, w: i32) -> Vec<(u64, i32, i32)> {
        let Some(id) = self.active else { return vec![] };
        let pair = self.beside.filter(|_| !self.fullscreen).and_then(|b| Some((b, self.pairs.iter().find(|p| p.has(id) && p.has(b))?)));
        let Some((b, p)) = pair else { return vec![(id, 0, w)] };
        let gap = self.scale(GAP);
        let l = (f64::from(w - gap) * p.part).round() as i32;
        let [left, right] = [(p.left, 0, l), (p.right, l + gap, w - gap - l)];
        // Открытая идёт последней: она выше остальных
        if p.left == b { vec![left, right] } else { vec![right, left] }
    }

    /// Создаёт движок для вкладки при первом обращении к ней
    fn ensure_view(&mut self, id: u64) {
        let Some(env) = self.env.clone() else { return };
        let (parent, bus, ads) = (hwnd(&self.window), self.bus.clone(), self.ads.clone());
        let Some(t) = self.tab_mut(id).filter(|t| t.host.is_none() && !t.inner()) else { return };
        let made = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), HOST_CLASS, PCWSTR::null(), WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 0, 1, 1, Some(parent), None, None, None)
        }
        .and_then(|h| {
            t.host = Some(h);
            webview::create_page(&env, h, id, t.private, &ads, &bus)
        });
        (t.loading, t.waiting) = (true, true);
        if let Err(e) = made {
            self.page_ready(id, Err(e));
        }
    }

    fn page_ready(&mut self, id: u64, made: windows::core::Result<ICoreWebView2Controller>) {
        let (active, animate, bus) = (self.active == Some(id) || self.beside == Some(id), self.animate_sites(), self.bus.clone());
        let (dark, version, on) = (self.dark_cfg.clone(), self.dark_ver, self.dark_on());
        let env = self.env.clone();
        self.ads.wait();
        let Some(t) = self.tab_mut(id) else {
            // Вкладку закрыли, пока движок создавался
            if let Ok(c) = made {
                let _ = unsafe { c.Close() };
            }
            return;
        };
        let (popup, private) = (t.popup.take(), t.private);
        t.opened = popup.is_some();
        let view = made.and_then(|ctl| unsafe {
            let web = ctl.CoreWebView2()?;
            ctl.SetIsVisible(active)?;
            if t.muted {
                let _ = web.cast::<ICoreWebView2_8>().and_then(|w| w.SetIsMuted(true));
            }
            t.script = (animate && webview::animate_sites(&web, id, &bus).is_ok()).then(String::new);
            if let Some(env) = &env {
                tools::menu(env, &ctl, id, in_background(), &bus)?;
            }
            Ok(View { ctl, web })
        });
        let url = HSTRING::from(&t.url);
        let begin = move |web: Option<&ICoreWebView2>| unsafe {
            let done = match (&popup, web) {
                (Some(p), Some(web)) => p.args.SetNewWindow(web).and_then(|()| p.args.SetHandled(true)),
                (None, Some(web)) => web.Navigate(&url),
                _ => Ok(()),
            };
            if let Some(p) = &popup {
                let _ = p.deferral.Complete();
            }
            done
        };
        let view = match view {
            // Переходим, только когда скрипт на месте: иначе первая страница мелькнёт белой
            Ok(v) if on => {
                let web = v.web.clone();
                let added = dark::add(&v.web, id, &dark[usize::from(private)], &bus, move || {
                    let _ = begin(Some(&web));
                });
                t.dark = added.is_ok().then(|| (version, String::new()));
                added.map(|()| v)
            }
            Ok(v) => begin(Some(&v.web)).map(|()| v),
            Err(e) => {
                let _ = begin(None);
                Err(e)
            }
        };
        match view {
            Ok(v) => {
                let web = v.web.clone();
                t.view = Some(v);
                if private {
                    let _ = profile::apply(&web, &self.settings, on);
                    if let Some(s) = &self.shell_ctl {
                        let _ = profile::set_downloads(&web, &profile::downloads(&s.web));
                    }
                }
            }
            Err(e) => {
                (t.loading, t.waiting) = (false, false);
                t.title = format!("Не удалось открыть вкладку: {}", e.message());
                if let Some(h) = t.host.take() {
                    let _ = unsafe { DestroyWindow(h) };
                }
            }
        }
        self.push = true;
        if active {
            self.layout();
            self.focus();
        }
    }

    fn refresh(&mut self, id: u64) {
        let Some(t) = self.tab_mut(id) else { return };
        let Some(v) = &t.view else { return };
        let url = text(|p| unsafe { v.web.Source(p) });
        let title = text(|p| unsafe { v.web.DocumentTitle(p) });
        if !url.is_empty() {
            t.url = url;
        }
        let retitled = t.title != title;
        t.title = title;
        if retitled && !t.private {
            let (url, title) = (t.url.clone(), t.title.clone());
            self.store.retitle(&url, &title);
        }
        self.push = true;
        self.touch();
        self.watch_clip(id);
    }

    /// Узнаёт о вставках спонсоров, если на вкладке открыли другой ролик
    fn watch_clip(&mut self, id: u64) {
        let on = self.settings.on("skips");
        let Some(t) = self.tab(id) else { return };
        let video = if on && !self.ads.allowed(&t.url, t.private) { skip::video(&t.url) } else { None };
        if t.clip.0 == video {
            return;
        }
        let had = !t.clip.1.is_empty();
        if let Some(t) = self.tab_mut(id) {
            t.clip = (video.clone(), vec![]);
        }
        if had {
            self.cut_clip(id);
        }
        if let Some(video) = video {
            self.skips.ask(id, video, !in_background(), self.bus.waker());
        }
    }

    fn cut_clip(&self, id: u64) {
        if let Some((t, v)) = self.tab(id).and_then(|t| Some((t, t.view.as_ref()?))) {
            webview::skip(&v.web, &t.clip.1, t.clip.0.as_deref().unwrap_or(""), &self.look, self.motion());
        }
    }

    /// Закрывает вкладку, если на ней не остался недописанный текст
    fn close(&mut self, id: u64) {
        if self.checks.iter().any(|c| c.0 == id) || self.drafts.iter().any(|d| d.1 == id && !d.2) {
            return;
        }
        let Some(t) = self.tab(id) else { return };
        match &t.view {
            // Спящая страница не ответит: помним, что на ней было
            Some(_) if t.asleep && t.draft => self.ask_draft(id, false),
            Some(v) if !t.asleep && !t.inner() && !t.blank() => {
                webview::draft(&v.web, id, &self.bus);
                self.checks.push((id, Instant::now() + DRAFT_WAIT));
            }
            _ => self.close_sure(id),
        }
    }

    fn draft_says(&mut self, id: u64, left: bool) {
        if let Some(t) = self.tab_mut(id) {
            t.draft = left;
        }
        if let Some(i) = self.checks.iter().position(|c| c.0 == id) {
            self.checks.remove(i);
            if left {
                // Второе нажатие подряд относилось к этой же вкладке
                self.later.retain(|l| !matches!(l, Later::Key(Shortcut::CloseTab)));
                self.ask_draft(id, false);
            } else {
                self.close_sure(id);
            }
            self.catch_up();
        }
        if let Some((wait, _)) = &mut self.quitting {
            let n = wait.len();
            wait.retain(|w| *w != id);
            if left && wait.len() < n {
                self.quitting = None;
                self.ask_draft(id, true);
            } else if wait.is_empty() {
                self.quit_clean();
            }
        }
    }

    /// Спрашивает на самой вкладке: видно, что именно пропадёт
    fn ask_draft(&mut self, id: u64, quit: bool) {
        self.drafts.retain(|d| !d.2 && d.1 != id);
        self.asked += 1;
        let first = self.drafts.is_empty();
        self.drafts.push((self.asked, id, quit));
        if first && self.active != Some(id) {
            self.activate(id);
        }
        if self.active == Some(id) {
            self.close_bubble();
            self.set_fullscreen(false);
            self.focus_shell();
        }
        self.push = true;
    }

    /// Выполняет отложенное; если опять пришлось ждать страницу, остаток снова встанет в очередь
    fn catch_up(&mut self) {
        if self.checks.is_empty() {
            for l in std::mem::take(&mut self.later) {
                match l {
                    Later::Say(m) => self.message(&m),
                    Later::Key(k) => self.shortcut(k),
                }
            }
        }
    }

    /// Страницы, которые не ответили вовремя, закрытию не мешают
    fn drafts_late(&mut self) {
        let now = Instant::now();
        while let Some(i) = self.checks.iter().position(|c| c.1 <= now) {
            let (id, _) = self.checks.remove(i);
            self.close_sure(id);
        }
        // Вкладку, которую ждали, могли закрыть и без ответа
        self.catch_up();
        if self.quitting.take_if(|q| q.1 <= now).is_some() {
            self.quit_clean();
        }
    }

    fn quit_clean(&mut self) {
        self.quitting = None;
        self.drafts_ok = true;
        self.begin_quit(false);
    }

    /// Открытая вкладка сначала доигрывает уход содержимого
    fn close_sure(&mut self, id: u64) {
        let Some(t) = self.tab(id) else { return };
        let animated = if t.inner() { self.motion() } else { self.animate_sites() && t.view.is_some() };
        if self.active != Some(id) || !animated || self.closing.is_some() || self.leaving.is_some() {
            return self.close_now(id);
        }
        if let Some(v) = &t.view {
            let _ = webview::animate_now(&v.web, "close");
        }
        self.closing = Some((id, Instant::now() + LEAVE));
        self.push = true;
    }

    /// Уход прерван следующим действием: вкладка закрывается сразу
    fn finish_closing(&mut self) {
        if let Some((id, _)) = self.closing.take() {
            self.close_now(id);
        }
    }

    fn finish_leaving(&mut self) {
        self.drafts_late();
        let now = Instant::now();
        if self.closing.is_some_and(|(_, at)| at <= now) {
            self.finish_closing();
        }
        if self.leaving.is_some_and(|at| at <= now) {
            self.quit = true;
        }
        if let Some(b) = &mut self.bubble {
            if b.leaving.is_some_and(|at| at <= now) {
                self.drop_bubble();
            } else if b.force.is_some_and(|at| at <= now) {
                b.force = None;
                b.ready = true;
                self.show_bubble();
            }
        }
        let Some(r) = &self.reveal else { return };
        let (id, uncover, force, last) = (r.tab, r.uncover, r.force, r.last);
        if uncover <= now && self.cover.is_some() && self.fade.is_none() {
            self.dissolve();
        }
        if force <= now {
            if now < last && self.tab(id).is_some_and(|t| t.loading)
                && let Some(r) = &mut self.reveal
            {
                r.force = now + Duration::from_millis(500);
            } else {
                self.show_page(id);
            }
        }
    }

    /// Новая страница проявляется поверх прежней или поверх интерфейса
    fn enter(&mut self, host: HWND) {
        if self.motion() {
            self.alpha(host, 0);
            // Если прежняя ещё сменялась, она замирает как есть: новая закроет её целиком
            self.fade = Some(Fade::new(host, true, 0.0));
        } else {
            self.settle();
            self.uncover();
        }
    }

    /// Прежняя страница уступает место странице самого браузера, когда та нарисована
    fn leave_cover(&mut self) {
        // Уже растворяется — пусть продолжает
        if self.cover.is_some() && self.fade.as_ref().is_none_or(|f| f.enter) {
            self.veil = Some(Instant::now() + Duration::from_millis(500));
        }
    }

    fn dissolve(&mut self) {
        self.veil = None;
        if !self.motion() {
            self.settle();
            self.uncover();
        } else if let Some(c) = &self.cover {
            let from = self.fade.as_ref().filter(|f| f.host == c.host).map_or(1.0, Fade::now);
            self.fade = Some(Fade::new(c.host, false, from));
        }
    }

    /// Смена страниц закончена: убирает всё, что осталось под новой
    fn finish_fade(&mut self) {
        let Some(f) = self.fade.take() else { return };
        if f.enter {
            self.alpha(f.host, 255);
        }
        // Проявившаяся страница уже сама прежняя: ждёт следующую
        if !f.enter || self.cover.as_ref().is_none_or(|c| c.host != f.host) {
            self.uncover();
        }
        if let Some(c) = self.below.take() {
            self.discard(c);
        }
        self.solid();
    }

    /// Доводит начатую смену страниц до конца сразу
    fn settle(&mut self) {
        self.finish_fade();
        if self.veil.take().is_some() {
            self.uncover();
        }
    }

    /// Следующий кадр: вырезы и смена страниц
    fn animate(&mut self) {
        if self.tasks_at.is_some_and(|at| at <= Instant::now()) {
            self.ask_tasks();
        }
        if self.fly.as_ref().is_some_and(|f| !f.step()) {
            self.fly = None;
            self.post(json!({"t": "landed"}));
        }
        if self.desk_out && self.reveal.is_none() && self.fade.is_none() && self.veil.is_none() {
            self.desk_out = false;
            self.post(json!({"t": "desk_gone"}));
        }
        if let Some((id, place, at)) = self.pip.filter(|p| p.2 <= Instant::now()) {
            // Последнее известное место оставляем: окошко может закрыться как раз сейчас
            match self.tab(id).map(|t| t.view.as_ref().and_then(|v| webview::pip_place(&v.web))) {
                Some(now) => {
                    let place = now.or(place);
                    self.pip = Some((id, place, at.max(Instant::now()) + Duration::from_millis(if place.is_some() { 500 } else { 100 })));
                }
                None => self.pip = None,
            }
        }
        if self.held.as_ref().is_some_and(|h| h.until <= Instant::now()) {
            self.held = None;
        }
        if self.snap_at.is_some_and(|at| at <= Instant::now()) {
            self.snap();
        }
        // Страница, под которой видна ещё одна, сначала проявляется до конца
        if self.below.is_none() && self.veil.is_some_and(|at| at <= Instant::now()) {
            self.dissolve();
        }
        match &self.fade {
            Some(f) if f.over() => self.finish_fade(),
            Some(f) => self.alpha(f.host, level(f.now())),
            None => {}
        }
        self.roll_tools();
        if !self.holes.is_empty() {
            let moving = self.holes.iter().any(Hole::moving);
            let before = self.holes.len();
            self.holes.retain(|h| !h.closing || h.moving());
            if moving || self.rolling || before != self.holes.len() {
                self.cut();
            }
            self.rolling = moving;
        }
    }

    fn tools(&self) -> Option<&Tools> {
        self.tab(self.active?)?.tools.as_ref()
    }

    fn tools_of(&mut self, n: u64) -> Option<(u64, &mut Tools)> {
        self.tabs.iter_mut().find_map(|t| Some((t.id, t.tools.as_mut().filter(|t| t.n == n)?)))
    }

    fn open_tools(&mut self, what: What) {
        let (n, look) = (self.tools_n + 1, self.active.and_then(|id| self.tab(id)).map(|t| (t.id, t.host, t.view.is_some(), t.private)));
        let (Some(env), Some((id, Some(host), true, private))) = (self.env.clone(), look) else {
            return self.notice("Инструменты разработчика открываются на сайте");
        };
        let motion = self.motion();
        if let Some(t) = self.tab_mut(id).and_then(|t| t.tools.as_mut()) {
            if let Some((_, true)) = t.roll {
                // Ещё уезжают: возвращаем с того же места
                let part = if motion { t.part() } else { 1.0 };
                t.roll = Some((Instant::now().checked_sub(ROLL.mul_f64(1.0 - (1.0 - part).cbrt())).unwrap_or_else(Instant::now), false));
            }
            if t.ready {
                if let Some(l) = &t.link {
                    l.act(what);
                }
            } else {
                t.then = what;
            }
            return;
        }
        let made = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), HOST_CLASS, PCWSTR::null(), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, -30000, 0, 1, 1, Some(host), None, None, None) };
        let Ok(pane) = made else { return };
        self.tools_n = n;
        if let Some(t) = self.tab_mut(id) {
            t.tools = Some(Tools { n, host: pane, view: None, link: None, place: None, ready: false, then: what, roll: None, force: Some(Instant::now() + Duration::from_secs(12)) });
        }
        if let Err(e) = tools::create_tools(&env, pane, private, n, &self.bus) {
            self.tools_say(n, tools::Say::Made(Err(e)));
        }
    }

    fn tools_say(&mut self, n: u64, say: tools::Say) {
        let (look, bus, motion, active) = (self.look.clone(), self.bus.clone(), self.motion(), self.active);
        let Some((id, _)) = self.tools_of(n) else {
            if let tools::Say::Made(Ok(c)) = say {
                let _ = unsafe { c.Close() };
            }
            return;
        };
        let page = self.tab(id).and_then(|t| t.view.as_ref()).map(|v| v.web.clone());
        let private = self.tab(id).is_some_and(|t| t.private);
        let Some((_, t)) = self.tools_of(n) else { return };
        match say {
            tools::Say::Made(made) => {
                let opened = made.and_then(|ctl| {
                    let (web, page) = (unsafe { ctl.CoreWebView2()? }, page.ok_or_else(windows::core::Error::empty)?);
                    let _ = unsafe { ctl.SetIsVisible(active == Some(id)) };
                    let link = Link::new(&page, &web);
                    tools::open(&web, &link, &look, private, n, &bus)?;
                    (t.view, t.link) = (Some(View { ctl, web }), Some(link));
                    Ok(())
                });
                if opened.is_err() {
                    self.drop_tools(id);
                    self.notice("Не удалось открыть инструменты разработчика");
                }
            }
            tools::Say::Place(at) => t.place = Some(at),
            tools::Say::Ready => {
                if !t.ready {
                    (t.ready, t.force) = (true, None);
                    t.roll = motion.then(|| (Instant::now(), false));
                    if let Some(l) = &t.link {
                        l.act(t.then);
                    }
                    if active == Some(id) && let Some(v) = t.view.as_ref().filter(|_| !in_background()) {
                        let _ = unsafe { v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
                    }
                }
            }
            tools::Say::Close => return if active == Some(id) { self.close_tools() } else { self.drop_tools(id) },
        }
        self.layout();
    }

    /// Инструменты уезжают: сайт сразу занимает всё место под ними
    fn close_tools(&mut self) {
        let (motion, Some(id)) = (self.motion(), self.active) else { return };
        let Some(t) = self.tab_mut(id).and_then(|t| t.tools.as_mut()) else { return };
        if !t.ready || !motion {
            return self.drop_tools(id);
        }
        let part = t.part();
        t.roll = Some((Instant::now().checked_sub(ROLL.mul_f64(1.0 - part.cbrt())).unwrap_or_else(Instant::now), true));
        self.layout();
        self.focus();
    }

    fn drop_tools(&mut self, id: u64) {
        let Some(t) = self.tab_mut(id).and_then(|t| t.tools.take()) else { return };
        t.shut();
        self.layout();
        self.focus();
    }

    /// Ставит сайт и его инструменты по местам внутри вкладки
    fn place_tools(&self, t: &Tab, w: i32, h: i32) {
        let mut page = [0, 0, w, h];
        let whole = t.view.as_ref().is_some_and(|v| self.fullscreen && tools::wide(&v.web));
        if let Some(p) = &t.tools {
            let place = p.place.map(|a| {
                let [x, y, pw, ph] = a.map(|v| self.scale(v));
                [x.clamp(0, w), y.clamp(0, h), (x + pw).clamp(0, w), (y + ph).clamp(0, h)]
            });
            let shown = p.ready && !whole;
            if let Some(a) = place.filter(|_| shown && p.settled()) {
                page = a;
            }
            unsafe {
                let _ = SetWindowPos(p.host, Some(HWND_TOP), if shown { 0 } else { -4 * w }, 0, w, h, SWP_NOACTIVATE);
                if let Some(v) = &p.view {
                    let _ = v.ctl.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
                }
                // Панель видна вокруг места для сайта; пока выезжает — только у самого края
                let k = p.part();
                let to = place.unwrap_or([0, 0, w, h]);
                let [l, u, r, d] = std::array::from_fn(|i| { let full = f64::from([0, 0, w, h][i]); (full + (f64::from(to[i]) - full) * k).round() as i32 });
                let region = CreateRectRgn(0, 0, w, h);
                let hole = CreateRectRgn(l, u, r, d);
                if shown {
                    CombineRgn(Some(region), Some(region), Some(hole), RGN_DIFF);
                }
                let _ = DeleteObject(hole.into());
                SetWindowRgn(p.host, Some(region), true);
            }
        }
        if let Some(v) = &t.view {
            let [left, top, right, bottom] = page;
            let _ = unsafe { v.ctl.SetBounds(RECT { left, top, right, bottom }) };
        }
    }

    /// Следующий кадр панели инструментов
    fn roll_tools(&mut self) {
        let now = Instant::now();
        let late: Vec<u64> = self.tabs.iter().filter(|t| t.tools.as_ref().and_then(|t| t.force).is_some_and(|at| at <= now)).map(|t| t.id).collect();
        for id in late {
            self.drop_tools(id);
            self.notice("Не удалось открыть инструменты разработчика");
        }
        let mut done = vec![];
        let mut moving = false;
        for t in &mut self.tabs {
            let Some(p) = &mut t.tools else { continue };
            let Some((since, leaving)) = p.roll else { continue };
            moving = true;
            if since.elapsed() >= ROLL {
                p.roll = None;
                if leaving {
                    done.push(t.id);
                }
            }
        }
        for id in done {
            self.drop_tools(id);
        }
        if moving {
            self.layout();
        }
    }

    /// Вырезает в страницах места под меню, подсказками и сообщением
    fn cut(&self) {
        let y = self.page_top();
        let size = self.window.inner_size();
        let w = size.width as i32;
        let shown = [self.active, self.beside].into_iter().flatten().filter(|_| !self.desk).filter_map(|id| self.tab(id)?.host);
        let hosts: Vec<HWND> = shown.chain([&self.cover, &self.below].into_iter().flatten().flat_map(|c| [Some(c.host), c.mate.map(|m| m.0)]).flatten()).collect();
        let radius = self.scale(DROP_RADIUS);
        let holes: Vec<(&str, [i32; 4])> = self.holes.iter()
            .filter(|_| !self.fullscreen)
            .map(|h| (h.key.as_str(), h.now().map(|v| self.scale(v))))
            .filter(|(_, d)| d[2] > 0 && d[3] > 0)
            .collect();
        for &host in &hosts {
            unsafe {
                let region = (!holes.is_empty()).then(|| {
                    // Страница может стоять не у края окна, если рядом с ней вторая
                    let mut at = RECT::default();
                    let _ = GetWindowRect(host, &mut at);
                    let mut from = POINT { x: at.left, y: at.top };
                    let _ = ScreenToClient(hwnd(&self.window), &mut from);
                    let page = CreateRectRgn(0, 0, w, size.height as i32);
                    let out = |l, t, r, b| {
                        let part = CreateRectRgn(l - from.x, t - from.y, r - from.x, b - from.y);
                        CombineRgn(Some(page), Some(page), Some(part), RGN_DIFF);
                        let _ = DeleteObject(part.into());
                    };
                    for &(_, [dx, dy, dw, dh]) in &holes {
                        let r = rim::radius(radius, dw, dh);
                        out(dx, dy + r, dx + dw, dy + dh - r);
                        for row in 0..r {
                            let side = rim::inset(r, row);
                            out(dx + side, dy + row, dx + dw - side, dy + row + 1);
                            out(dx + side, dy + dh - 1 - row, dx + dw - side, dy + dh - row);
                        }
                    }
                    page
                });
                SetWindowRgn(host, region, true);
            }
        }
        // Дуги углов дорисовываем поверх страницы: сам вырез полупрозрачным не бывает
        let color = rim::color(self.look["popline"].as_str().unwrap_or(""));
        let mut rims = self.rims.borrow_mut();
        rims.retain(|r| !hosts.is_empty() && holes.iter().any(|h| h.0 == r.key));
        for &(key, d) in holes.iter().filter(|_| !hosts.is_empty()) {
            let at = rims.iter().position(|r| r.key == key).or_else(|| {
                rims.push(Rim::new(key, hwnd(&self.window), BUBBLE_CLASS)?);
                Some(rims.len() - 1)
            });
            if let Some(i) = at {
                rims[i].put(d, radius, y, color);
            }
        }
    }

    /// Где начинается страница: под полосой вкладок и закладками
    fn page_top(&self) -> i32 {
        let mark = if self.beside.is_some() { MARK } else { 0.0 };
        if self.fullscreen { 0 } else { self.scale(if self.bar() { TOP + BAR } else { TOP } + mark) }
    }

    /// Убирает с экрана прежнюю страницу
    fn uncover(&mut self) {
        if let Some(c) = self.cover.take() {
            self.discard(c);
        }
    }

    fn discard(&mut self, c: Cover) {
        self.fade.take_if(|f| f.host == c.host);
        unsafe {
            for (host, id) in c.tab.map(|id| (c.host, id)).into_iter().chain(c.mate) {
                // Обычный вид возвращаем уже спрятанной
                let _ = ShowWindow(host, SW_HIDE);
                set_alpha(host, 255);
                if let Some(t) = self.tab_mut(id) {
                    t.seen = Instant::now();
                    for v in t.views() {
                        let _ = v.ctl.SetIsVisible(false);
                    }
                }
            }
            if c.tab.is_none() {
                if let Some(t) = &c.tools {
                    t.shut();
                }
                self.bury(c.was, c.host, c.view);
            }
        }
    }

    /// Уничтожает закрытую страницу; если она ещё качает файл — прячет, пока не докачает
    fn bury(&mut self, page: u64, host: HWND, view: Option<View>) {
        unsafe {
            match view {
                Some(view) if self.downs.holds(page) => {
                    let _ = ShowWindow(host, SW_HIDE);
                    let _ = view.ctl.SetIsVisible(false);
                    // Сам сайт работать больше не должен
                    let _ = view.web.cast::<ICoreWebView2_8>().and_then(|w| w.SetIsMuted(true));
                    let _ = view.web.Navigate(w!("about:blank"));
                    self.parked.push(Parked { page, host, view });
                }
                view => {
                    if let Some(v) = view {
                        let _ = v.ctl.Close();
                    }
                    let _ = DestroyWindow(host);
                }
            }
        }
    }

    /// Закрывает спрятанные страницы, которые всё докачали
    fn sweep_parked(&mut self) {
        let (keep, done): (Vec<_>, Vec<_>) = self.parked.drain(..).partition(|p| self.downs.holds(p.page));
        self.parked = keep;
        for p in done {
            self.bury(p.page, p.host, Some(p.view));
        }
    }

    /// Показывает новую страницу не позже этого срока, даже если она не сообщит о первом кадре
    fn show_within(&mut self, id: u64, ms: u64) {
        let at = Instant::now() + Duration::from_millis(ms);
        if let Some(r) = self.reveal.as_mut().filter(|r| r.tab == id) {
            (r.force, r.last) = (r.force.min(at), r.last.min(at));
        }
    }

    /// Новая страница готова: ставим её на место и сразу убираем прежнюю
    fn show_page(&mut self, id: u64) {
        if self.reveal.as_ref().is_some_and(|r| r.tab == id) {
            self.reveal = None;
            if let Some(h) = self.tab(id).and_then(|t| t.host) {
                self.enter(h);
            }
            self.layout();
        }
    }

    /// Окно закрывается после анимации; повторная просьба закрывает его сразу
    fn begin_quit(&mut self, sure: bool) {
        if self.quitting.is_some() {
            return;
        }
        if !std::mem::take(&mut self.drafts_ok) && !sure && self.leaving.is_none() && self.shell_ctl.is_some() {
            let pages = || self.tabs.iter().filter(|t| !t.inner() && !t.blank());
            if let Some(id) = pages().find(|t| t.asleep && t.draft).map(|t| t.id) {
                self.unfold();
                return self.ask_draft(id, true);
            }
            let wait: Vec<u64> = pages().filter(|t| !t.asleep).filter_map(|t| {
                webview::draft(&t.view.as_ref()?.web, t.id, &self.bus);
                Some(t.id)
            }).collect();
            if !wait.is_empty() {
                self.quitting = Some((wait, Instant::now() + DRAFT_WAIT));
                return;
            }
        }
        let unfinished = self.downs.active();
        if unfinished > 0 && !sure && self.shell_ctl.is_some() {
            self.unfold();
            self.set_fullscreen(false);
            self.focus_shell();
            self.post(json!({"t": "stay", "n": unfinished}));
            return;
        }
        self.finish_closing();
        self.save();
        if self.leaving.is_some() || !self.motion() || self.window.is_minimized() || self.shell_ctl.is_none() {
            self.quit = true;
            return;
        }
        self.post(json!({"t": "bye"}));
        if self.animate_sites()
            && let Some(w) = self.active_web()
        {
            let _ = webview::animate_now(w, "close");
        }
        self.leaving = Some(Instant::now() + LEAVE);
    }

    /// Вопрос из свёрнутого окна никто не увидит
    fn unfold(&self) {
        if self.window.is_minimized() {
            self.window.set_minimized(false);
        }
    }

    fn close_now(&mut self, id: u64) {
        if self.active == Some(id) || self.beside == Some(id) || [&self.cover, &self.below].into_iter().flatten().any(|c| c.tab == Some(id)) {
            self.finish_fade();
        }
        for c in [&mut self.cover, &mut self.below].into_iter().flatten() {
            c.mate.take_if(|m| m.1 == id);
        }
        // Страница рядом остаётся на экране, если она там уже была
        let near = self.beside.filter(|_| self.active == Some(id));
        self.stay = near.filter(|_| self.reveal.is_none() || !self.joint);
        let side = self.beside == Some(id) && self.reveal.is_none();
        self.beside.take_if(|b| *b == id);
        self.pairs.retain(|p| !p.has(id));
        if self.closing.is_some_and(|(c, _)| c == id) {
            self.closing = None;
        }
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        if self.active == Some(id) && self.fullscreen {
            self.set_fullscreen(false);
        }
        // Без ответа страница не даст себя закрыть
        self.asks.retain(|a| a.tab != id);
        self.offers.retain(|o| o.tab != id);
        self.checks.retain(|c| c.0 != id);
        self.drafts.retain(|d| d.1 != id);
        self.floating.take_if(|f| *f == id);
        let t = self.tabs.remove(i);
        let t_back = t.opener.filter(|_| t.back);
        self.ads.forget(t.id);
        if let Some(p) = &t.popup {
            unsafe {
                let _ = p.args.SetHandled(true);
                let _ = p.deferral.Complete();
            }
        }
        let on_screen = self.active == Some(id) && self.reveal.is_none();
        if self.reveal.as_ref().is_some_and(|r| r.tab == id) {
            self.reveal = None;
        }
        let covering = self.cover.as_ref().is_some_and(|c| c.tab == Some(id));
        if let Some(host) = t.host {
            let closed = Cover { host, tab: None, was: id, view: t.view, tools: t.tools, mate: None };
            if side {
                self.settle();
                self.uncover();
                self.cover = Some(closed);
                self.layout();
                self.melt();
            } else if covering {
                // Ещё видна, пока рисуется новая страница: уничтожим, когда та встанет на место
                self.cover = Some(closed);
            } else if on_screen {
                self.uncover();
                self.cover = Some(closed);
            } else {
                // Не на экране: уничтожаем сразу, не трогая то, что показано
                let shown = self.cover.replace(closed);
                self.uncover();
                self.cover = shown;
            }
        }
        if !t.private && !t.url.is_empty() && !t.url.starts_with(INNER) {
            self.closed.push(SavedTab { url: t.url, title: t.title, icon: t.icon, pinned: false });
            if self.closed.len() > 30 {
                self.closed.remove(0);
            }
        }
        if t.private && !self.tabs.iter().any(|t| t.private) && self.downs.forget_private() {
            self.show_downs(false, None);
        }
        self.push = true;
        self.touch();
        if self.active == Some(id) {
            self.active = None;
            let back = t_back.filter(|o| self.tab(*o).is_some());
            match near.or(back).or(self.tabs.get(i).or(self.tabs.last()).map(|t| t.id)) {
                Some(next) => {
                    // Закрыли карточку на столе: стол остаётся
                    let desk = self.desk;
                    self.activate(next);
                    if desk {
                        self.desk_opened();
                    }
                }
                None => {
                    self.set_live(Vec::new());
                    self.desk_out |= std::mem::take(&mut self.desk);
                    self.leave_cover();
                    self.focus();
                }
            }
        }
    }

    /// Видна ли панель закладок: пустая место не занимает
    fn bar(&self) -> bool {
        self.marked && self.settings.on("bar")
    }

    fn marks_changed(&mut self) {
        let was = self.bar();
        self.marked = !self.store.bookmarks().is_empty() || !self.store.folders().is_empty();
        self.marks_new = true;
        self.push = true;
        // Страницу трогаем, только если панель появилась или исчезла
        if self.bar() != was {
            self.layout();
        }
    }

    // ---- окно

    fn scale(&self, v: f64) -> i32 {
        (v * self.window.scale_factor()).round() as i32
    }

    fn layout(&mut self) {
        let size = self.window.inner_size();
        let (w, h) = (size.width as i32, size.height as i32);
        if w == 0 || h == 0 {
            return;
        }
        let wide = self.fullscreen && self.active.and_then(|id| self.tab(id)).is_some_and(|t| t.host.is_some());
        let turned = wide != self.opaque;
        if turned {
            self.opaque = wide;
            opaque(&self.window, wide);
        }
        if let Some(v) = &self.shell_ctl {
            // Интерфейс лежит под страницей и тоже был бы виден в полях вокруг видео
            let x = if wide { -4 * w } else { 0 };
            let _ = unsafe { v.ctl.SetBounds(RECT { left: x, top: 0, right: x + w, bottom: h }) };
        }
        // Страница занимает всё до самых краёв окна: размер меняют за невидимую рамку Windows снаружи
        let y = self.page_top();
        let ph = (h - y).max(1);
        let shown: Vec<_> = self.places(w).into_iter().filter_map(|(id, x, pw)| self.tab(id).and_then(|t| Some((t, t.host?, x, pw.max(1))))).collect();
        if !shown.iter().any(|s| Some(s.0.id) == self.active) {
            return;
        }
        unsafe {
            for &(t, host, x, pw) in &shown {
                // Страница за краем окна дорисовывает первый кадр
                let waits = self.reveal.is_some() && (Some(t.id) == self.active || self.joint);
                let _ = SetWindowPos(host, Some(HWND_TOP), if waits || self.desk { -4 * w } else { x }, y, pw, ph, SWP_NOACTIVATE);
                if wide || turned {
                    underlay(host, if wide { 0 } else { UNDER });
                }
            }
            self.cut();
            for &(t, _, _, pw) in &shown {
                self.place_tools(t, pw, ph);
            }
            if let Some(b) = &self.bubble {
                let _ = SetWindowPos(b.host, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
        }
    }

    fn moved(&self) {
        // Без этого выпадающие списки страниц появляются на старом месте
        let [page, beside] = [self.active, self.beside].map(|id| self.tab(id?)?.view.as_ref());
        for v in [page, beside, self.tools().and_then(|t| t.view.as_ref()), self.shell_ctl.as_ref(), self.bubble.as_ref().and_then(|b| b.view.as_ref())].into_iter().flatten() {
            let _ = unsafe { v.ctl.NotifyParentWindowPositionChanged() };
        }
    }

    fn focus(&self) {
        // Пока страница ждёт ответа, печатают в вопрос
        let asking = self.asks.iter().any(|a| Some(a.tab) == self.active && a.stops());
        let page = self.active.filter(|_| !asking && !self.desk).and_then(|id| self.tab(id)).and_then(|t| t.view.as_ref());
        if let Some(v) = page.or(self.shell_ctl.as_ref()).filter(|_| self.window.is_visible() && !in_background()) {
            let _ = unsafe { v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
    }

    fn set_fullscreen(&mut self, on: bool) {
        if self.fullscreen != on {
            self.close_bubble();
            self.fullscreen = on;
            if in_background() {
                // В проверках окно стоит за краем экрана, настоящий полный экран вернул бы его на монитор
                self.window.set_inner_size(if on { PhysicalSize::new(1920, 1080) } else { PhysicalSize::new(1280, 820) });
            } else {
                self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
            }
            self.layout();
            self.push = true;
        }
    }

    fn describe_extensions(&mut self) {
        let list = self.extensions.iter().map(|e| {
            let dir = self.store.extension_dir(&e.id).unwrap_or_default();
            json!({"id": e.id, "name": e.name, "on": e.enabled, "dir": dir, "store": self.from_store(&e.id), "info": profile::manifest(&dir)})
        });
        self.extensions_json = list.collect();
        self.push = true;
    }

    // ---- всплывающее окно расширения

    fn open_bubble(&mut self, ext: String, page: String) {
        self.drop_bubble();
        let Some(env) = self.env.clone() else { return };
        let (n, parent) = (self.next_id, hwnd(&self.window));
        self.next_id += 1;
        let host = unsafe {
            CreateWindowExW(WS_EX_TRANSPARENT, BUBBLE_CLASS, PCWSTR::null(), WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 0, 1, 1, Some(parent), None, None, None)
        };
        let Ok(host) = host else { return };
        let force = Some(Instant::now() + Duration::from_secs(4));
        self.bubble = Some(Bubble { n, ext, page, host, view: None, size: (320.0, 40.0), rect: None, ready: false, opened: false, force, leaving: None });
        if let Err(e) = bubble::create_bubble(&env, host, n, &self.bus) {
            self.bubble_says(n, Say::Made(Err(e)));
        }
    }

    fn bubble_says(&mut self, n: u64, say: Say) {
        // Инкогнито расширению не показываем: пусть считает, что вкладки нет
        let over = self.active.and_then(|id| self.tab(id)).filter(|t| !t.private && !t.inner());
        let over = over.map_or(Over { url: String::new(), title: String::new() }, |t| Over { url: t.url.clone(), title: t.title.clone() });
        let (calm, edge, bus) = (!self.motion(), self.bubble_edge.clone(), self.bus.clone());
        let Some(b) = self.bubble.as_mut().filter(|b| b.n == n) else {
            if let Say::Made(Ok(c)) = say {
                let _ = unsafe { c.Close() };
            }
            return;
        };
        let root = format!("chrome-extension://{}/", b.ext);
        match say {
            Say::Made(made) => {
                let worker = self.store.extension_dir(&b.ext).is_some_and(|d| !profile::read_json(&Path::new(&d).join("manifest.json")).unwrap_or_default()["background"].is_null());
                let view = made.and_then(|ctl| unsafe {
                    // Прозрачный фон: углы и рамку гладко рисует сама страница поверх сайта
                    ctl.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
                    let web = ctl.CoreWebView2()?;
                    bubble::open(&web, &root, &b.page, &over, worker, calm, &edge, n, &bus)?;
                    Ok(View { ctl, web })
                });
                match view {
                    Ok(v) => b.view = Some(v),
                    Err(e) => {
                        self.drop_bubble();
                        self.notice(&format!("Окно расширения не открылось: {}", e.message()));
                        return;
                    }
                }
                self.fit_bubble();
            }
            Say::Warned => {
                if let Some(v) = b.view.as_ref().filter(|_| !b.opened) {
                    let _ = unsafe { v.web.Navigate(&HSTRING::from(format!("{root}{}", b.page))) };
                    b.opened = true;
                }
            }
            Say::Size(w, h) => {
                b.size = (w, h);
                if b.rect.is_some() { self.show_bubble() } else { self.fit_bubble() }
            }
            Say::Ready => {
                (b.ready, b.force) = (true, None);
                self.show_bubble();
            }
            Say::Close => {
                self.close_bubble();
            }
            Say::Done => {
                if self.close_bubble() {
                    self.focus();
                }
            }
        }
    }

    /// Размер окна: сколько просит содержимое, но не больше, чем разрешает Chrome и помещается у нас
    fn bubble_size(&self, b: &Bubble) -> (f64, f64) {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        (b.size.0.clamp(160.0, 800.0).min(s.width - 18.0), b.size.1.clamp(40.0, 600.0).min(s.height - TOP - 14.0))
    }

    /// Пока окно не показано, страница рисуется за краем, но уже в своём размере
    fn fit_bubble(&self) {
        let Some(b) = &self.bubble else { return };
        let (w, h) = self.bubble_size(b);
        let (w, h) = (self.scale(w), self.scale(h));
        unsafe {
            let _ = SetWindowPos(b.host, Some(HWND_TOP), -4 * w.max(800), 0, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if let Some(v) = &b.view {
                let _ = v.ctl.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
                let _ = v.ctl.SetIsVisible(true);
            }
        }
    }

    /// Просит интерфейс нарисовать рамку нужного размера; в ответ придёт `bubble_at`
    fn show_bubble(&self) {
        if let Some(b) = self.bubble.as_ref().filter(|b| b.ready && b.leaving.is_none()) {
            let (w, h) = self.bubble_size(b);
            self.post(json!({"t": "bubble", "w": w, "h": h}));
        }
    }

    fn place_bubble(&mut self, rect: [f64; 4]) {
        let [x, y, w, h] = rect.map(|v| self.scale(v));
        let (r, bg) = (self.scale(DROP_RADIUS) * 2 - 4, in_background());
        let Some(b) = self.bubble.as_mut().filter(|b| b.leaving.is_none() && h > 0) else { return };
        let Some(v) = &b.view else { return };
        let first = b.rect.replace(rect).is_none();
        unsafe {
            // Углы скругляет страница; обрезка чуть шире и лишь не даёт углам перехватывать щелчки
            SetWindowRgn(b.host, Some(CreateRoundRectRgn(0, 0, w + 1, h + 1, r, r)), true);
            let _ = v.ctl.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
            let _ = SetWindowPos(b.host, Some(HWND_TOP), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if first {
                bubble::play(&v.web, "go");
                let _ = v.ctl.NotifyParentWindowPositionChanged();
                if !bg {
                    let _ = v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
        }
    }

    /// Начинает закрытие; `false`, если закрывать нечего
    fn close_bubble(&mut self) -> bool {
        let motion = self.motion();
        let Some(b) = self.bubble.as_mut() else { return false };
        if b.leaving.is_some() {
            return false;
        }
        b.leaving = Some(Instant::now() + if motion && b.rect.is_some() { BUBBLE_LEAVE } else { Duration::ZERO });
        if let Some(v) = &b.view {
            bubble::play(&v.web, "leave");
        }
        true
    }

    fn drop_bubble(&mut self) {
        let Some(b) = self.bubble.take() else { return };
        self.bury(down::bubble_page(b.n), b.host, b.view);
        self.post(json!({"t": "bubble", "h": 0}));
    }

    // ---- вопросы сайтов

    fn asked_by(&mut self, mut a: Ask) {
        let Some(t) = self.tab_mut(a.tab) else { return };
        if a.chatter() {
            t.talks += 1;
            if t.hush {
                return;
            }
        }
        self.asked += 1;
        a.n = self.asked;
        let (tab, stops) = (a.tab, a.stops());
        self.asks.push(a);
        self.push = true;
        // Остальные вопросы печатать не мешают
        if stops && self.active == Some(tab) {
            self.close_bubble();
            self.set_fullscreen(false);
            self.focus_shell();
        }
    }

    // ---- пароли

    /// Страница сообщила о входе. Сайт берём не с её слов, а из адреса, который назвал движок
    fn login_says(&mut self, id: u64, from: &str, m: &Value) {
        let site = input::host(from).to_lowercase();
        if !otp::safe(from) || self.tab(id).is_none() {
            return;
        }
        if let Some(on) = m["ask"].as_bool() {
            if self.active == Some(id) {
                self.post(json!({"t": "logins", "on": on, "list": if on { self.passes.here(from) } else { vec![] }}));
            }
            return;
        }
        let keep = self.settings.on("passwords");
        let Some(t) = self.tab_mut(id).filter(|t| keep && !t.private) else { return };
        if m["gone"] == true {
            self.offer_login(id);
            return;
        }
        let text = |k: &str| m[k].as_str().unwrap_or("").trim_end_matches(['\r', '\n']).to_owned();
        let (mut user, password) = (text("user"), text("password"));
        if password.is_empty() {
            t.named = (site, user);
            return;
        }
        if user.is_empty() && t.named.0 == site {
            user = t.named.1.clone();
        }
        t.typed = Some(Typed { site, user, password, fresh: m["fresh"] == true, at: Instant::now() });
    }

    /// Вход удался: предлагаем сохранить, если этого пароля ещё нет
    fn offer_login(&mut self, id: u64) {
        let Some(mut typed) = self.tab_mut(id).and_then(|t| t.typed.take()).filter(|t| !t.stale()) else { return };
        let Some(known) = self.passes.wanted(&mut typed) else { return };
        typed.at = Instant::now();
        self.asked += 1;
        self.offers.retain(|o| o.tab != id);
        self.offers.push(Offer { n: self.asked, tab: id, typed, known });
        self.push = true;
    }

    fn read_rights(&self) {
        if let Some(s) = &self.shell_ctl {
            let _ = asks::rights(&s.web, &self.bus);
        }
    }

    // ---- поиск по странице

    fn find(&mut self, what: &str, go: &str) {
        let (Some(id), Some(env), bus) = (self.active, self.env.clone(), self.bus.clone()) else { return };
        let Some(t) = self.tab_mut(id) else { return };
        let Some(web) = t.view.as_ref().map(|v| v.web.clone()) else { return };
        if t.finder.is_none() && go != "stop" {
            t.finder = find::attach(&web, id, &bus).ok();
        }
        let Some(f) = &t.finder else { return };
        let _ = unsafe {
            match go {
                "next" => f.FindNext(),
                "back" => f.FindPrevious(),
                _ if go == "stop" || what.is_empty() => f.Stop(),
                _ => find::start(&env, f, what, id, &bus),
            }
        };
    }

    // ---- масштаб

    fn zoom(&mut self, by: i8) {
        const STEPS: [f64; 15] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0];
        let Some(v) = self.active.and_then(|id| self.tab(id)).and_then(|t| t.view.as_ref()) else { return };
        let now = factor(v);
        let to = match by {
            0 => 1.0,
            1 => STEPS.into_iter().find(|s| *s > now + 0.01).unwrap_or(4.0),
            _ => STEPS.into_iter().rev().find(|s| *s < now - 0.01).unwrap_or(0.25),
        };
        let _ = unsafe { v.ctl.SetZoomFactor(to) };
        if let Some(id) = self.active {
            self.zoomed(id);
        }
    }

    /// Запоминает масштаб сайта. Пока страница меняется, движок двигает его сам: это не считается
    fn zoomed(&mut self, id: u64) {
        let Some(t) = self.tab(id).filter(|t| t.nav == t.doc && !t.inner()) else { return };
        let Some(z) = t.view.as_ref().map(factor) else { return };
        let (host, private) = (input::host(&t.url).to_owned(), t.private);
        self.push = true;
        if private || host.is_empty() || self.zooms.get(&host).copied().unwrap_or(1.0) == z {
            return;
        }
        if (z - 1.0).abs() < 0.01 { self.zooms.remove(&host); } else { self.zooms.insert(host, z); }
        let _ = self.store.set("zooms", &json!(self.zooms).to_string());
    }

    fn apply_zoom(&self, id: u64) {
        let Some(t) = self.tab(id) else { return };
        let Some(v) = &t.view else { return };
        let z = self.zooms.get(input::host(&t.url)).copied().unwrap_or(1.0);
        if (factor(v) - z).abs() > 0.001 {
            let _ = unsafe { v.ctl.SetZoomFactor(z) };
        }
    }

    // ---- копирование выделением и перевод

    fn copy_text(&self, text: &str) {
        let done = if in_background() { self.post(json!({"t": "copied", "text": text})); true } else { otp::copy(hwnd(&self.window), text, false) };
        self.notice(if done { "Скопировано" } else { "Буфер обмена занят другой программой, попробуй ещё раз" });
    }

    /// Текст из рамки прочитан: сразу в буфер и в окошко. `fresh` — окошка ещё нет, его нужно открыть
    fn text_read(&self, text: &str, fresh: bool) {
        if fresh {
            self.focus_shell();
        }
        if !text.is_empty() {
            self.copy_text(text);
        }
        self.post(json!({"t": "read", "text": text, "fresh": fresh}));
    }

    fn grab_text(&mut self, color: &str) {
        if self.grab.is_some() {
            return self.ungrab();
        }
        let Some((id, web)) = self.active.and_then(|id| self.tab(id)).filter(|t| !t.inner() && !t.blank()).and_then(|t| Some((t.id, t.view.as_ref()?.web.clone()))) else {
            return self.notice("Открой сайт и обведи на нём нужное место");
        };
        self.grabs += 1;
        self.grab = Some((id, self.grabs));
        webview::grab(&web, id, self.grabs, color, &self.bus);
        self.focus();
        self.notice("Обведи место рамкой: текст скопируется, картинку можно будет сохранить. Передумаешь — Esc");
        self.push = true;
    }

    fn ungrab(&mut self) {
        if let Some((id, _)) = self.grab.take() {
            if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) {
                webview::ungrab(&v.web);
            }
            self.push = true;
        }
    }

    fn translate_text(&mut self, text: &str, to: Option<&str>) {
        self.phrase = text.trim().chars().take(translate::MOST).collect();
        if self.phrase.is_empty() {
            return;
        }
        self.translate(to);
    }

    /// `to` — язык выбрали сами; иначе текст, который уже на нужном языке, переведём в обратную сторону
    fn translate(&mut self, to: Option<&str>) {
        let (text, exact, to) = (self.phrase.clone(), to.is_some(), to.unwrap_or(self.settings.str("translate")).to_owned());
        let ((tx, rx), wake) = (channel(), self.bus.waker());
        std::thread::spawn(move || {
            let _ = tx.send(translate::run(&text, &to, exact));
            let _ = wake.send_event(());
        });
        // Ответ на прежнюю просьбу больше не нужен
        self.translating = Some(rx);
        self.post(json!({"t": "tr", "busy": true}));
    }

    fn translation_came(&mut self) {
        let Some(got) = self.translating.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.translating = None;
        match got {
            Some(d) => {
                self.post(json!({"t": "tr", "from": d.from, "to": d.to, "text": d.text}));
                self.translated = d.text;
            }
            None => self.post(json!({"t": "tr", "bad": true})),
        }
    }

    // ---- видео поверх окон

    /// Видео из окошка возвращается на открытую вкладку
    fn pip_says(&mut self, id: u64, now: &str) {
        if now == "on" {
            (self.pip_hit, self.pip_ours) = (None, None);
            self.pip = Some((id, None, Instant::now() + Duration::from_millis(50)));
            return;
        }
        // Окошко уже заняло видео другой вкладки
        let Some((_, place, _)) = self.pip.filter(|p| p.0 == id) else { return };
        if now == "left" {
            let (mut at, edge) = (POINT::default(), |v| self.scale(v));
            self.pip_hit = place.filter(|_| unsafe { GetCursorPos(&mut at) }.is_ok()).and_then(|r| {
                let (x, y) = (r.right - at.x, at.y - r.top);
                // Справа вверху окошка: крестик, левее него «вернуться на вкладку»
                if !(0..edge(44.0)).contains(&y) { None } else if (0..edge(35.0)).contains(&x) { Some(false) } else if (edge(35.0)..edge(64.0)).contains(&x) { Some(true) } else { None }
            });
            return;
        }
        self.pip = None;
        self.floating.take_if(|f| *f == id);
        let ours = self.pip_ours.take().is_some_and(|at| at.elapsed() < Duration::from_secs(2));
        // Место окошка известно, только если оно и правда было: одним сообщением сайт вкладку не откроет
        if !ours && place.is_some() && self.pip_hit.take().unwrap_or(now == "tab") {
            if self.active != Some(id) || self.desk {
                self.activate(id);
            }
            self.unfold();
            if !in_background() {
                self.window.set_focus();
            }
        }
    }

    fn float_back(&mut self, id: u64) {
        if self.floating.take_if(|f| *f == id).is_some()
            && let Some(v) = self.tab(id).and_then(|t| t.view.as_ref())
        {
            webview::float(&v.web, id, "back", &self.bus);
            self.pip_ours = Some(Instant::now());
        }
    }

    fn float_video(&self) {
        let Some(web) = self.active_web() else { return };
        let bus = self.bus.clone();
        bubble::ask(web, "", "Runtime.evaluate", &json!({"expression": webview::script(include_str!("../ui/pip.js")), "userGesture": true, "awaitPromise": true, "returnByValue": true}), move |v| {
            match v["result"]["value"].as_str() {
                Some("ok") => {}
                Some("none") => bus.send(Ev::Notice("На этой странице видео не нашлось".into())),
                _ => bus.send(Ev::Notice("Это видео поверх окон не показывается".into())),
            }
        });
    }

    // ---- обновление

    fn look_update(&mut self, said: bool) {
        self.look_said |= said;
        if self.looking.is_some() || update::source().is_none() {
            return;
        }
        let (tx, rx) = channel();
        let (wake, dir) = (self.bus.waker(), self.fresh_dir.clone());
        std::thread::spawn(move || {
            let _ = tx.send(update::look(&dir));
            let _ = wake.send_event(());
        });
        self.looking = Some(rx);
        self.push = true;
    }

    fn update_came(&mut self) {
        let Some(got) = self.looking.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.looking = None;
        self.push = true;
        let said = std::mem::take(&mut self.look_said);
        match got {
            Ok(Some(r)) => {
                self.looked.clear();
                if said || self.fresh.as_ref().is_none_or(|f| f.version != r.version) {
                    self.post(json!({"t": "fresh", "version": r.version}));
                }
                self.fresh = Some(r);
            }
            Ok(None) => self.looked = "Стоит последняя версия".into(),
            // Нет сети — не повод отвлекать
            Err(e) => self.looked = format!("Не проверилось: {e}"),
        }
    }

    /// Сама проверка — вскоре после запуска и потом раз в полсуток
    fn update_tick(&mut self) {
        if !in_background() && self.settings.on("update") && self.look_at <= Instant::now() {
            self.look_at = Instant::now() + Duration::from_secs(12 * 3600);
            self.look_update(false);
        }
    }

    fn renew(&mut self) {
        let Some(r) = &self.fresh else { return };
        if self.downs.active() > 0 {
            self.notice("Обновлюсь, когда закончатся загрузки. Нажми ещё раз после них");
        } else if in_background() {
            self.post(json!({"t": "ran", "path": r.file}));
        } else if let Err(e) = update::run(r) {
            self.notice(&format!("Обновление не запустилось: {e}"));
        }
    }

    // ---- загрузки

    fn down_says(&mut self, say: down::Say) {
        match say {
            down::Say::Pack(tab, id) => {
                self.leave_empty(tab);
                if self.extensions.iter().any(|e| e.id == id) {
                    self.notice("Это расширение уже установлено");
                } else {
                    self.wanted = Some(id.clone());
                    self.fetch_pack(id, false);
                }
            }
            down::Say::New { tab, private, op } => {
                self.downs.add(tab, op, private, &self.bus);
                self.downs_changed();
                self.launch();
                self.leave_empty(tab);
            }
            down::Say::More(id) => {
                let end = self.downs.read(id);
                self.show_downs(false, end);
            }
            down::Say::Turn(id) => {
                let end = self.downs.read(id);
                self.sweep_parked();
                if !self.tabs.iter().any(|t| t.private) {
                    self.downs.forget_private();
                }
                self.downs.save(&self.store, self.settings.on("history"));
                self.show_downs(false, end);
            }
        }
    }

    /// Отправляет кружок от места щелчка к кнопке загрузок
    fn launch(&mut self) {
        if !self.motion() || self.fullscreen || self.window.is_minimized() || self.shell_ctl.is_none() {
            return;
        }
        let size = self.window.inner_size();
        let (w, h) = (f64::from(size.width), f64::from(size.height));
        let mut p = POINT::default();
        let here = !in_background() && unsafe { GetCursorPos(&mut p).is_ok() && ScreenToClient(hwnd(&self.window), &mut p).as_bool() };
        let at = (f64::from(p.x), f64::from(p.y));
        // Файл мог начаться и без щелчка в окне
        let inside = here && (0.0..w).contains(&at.0) && (0.0..h).contains(&at.1);
        self.fly_from = Some(if inside { at } else { (w / 2.0, h * 0.7) });
        self.post(json!({"t": "fly"}));
    }

    // ---- диспетчер задач

    fn tasks_open(&self) -> bool {
        self.solo.as_ref().is_some_and(|s| s.view.is_some() && !s.window.is_minimized())
    }

    /// Открывает окно диспетчера; если оно уже есть — поднимает его
    fn open_solo(&mut self, target: &EventLoopWindowTarget<()>) {
        if let Some(s) = &self.solo {
            s.window.set_minimized(false);
            if !in_background() {
                s.window.set_focus();
            }
            return;
        }
        let Some(env) = self.env.clone() else { return };
        let (size, scale) = (self.window.outer_size(), self.window.scale_factor());
        let made = WindowBuilder::new()
            .with_title("Диспетчер задач — Lumi")
            .with_window_icon(Icon::from_resource(1, Some(PhysicalSize::new(16, 16))).ok())
            .with_taskbar_icon(Icon::from_resource(1, Some(PhysicalSize::new(bar_icon(), bar_icon()))).ok())
            .with_window_classname("VioletTasks")
            .with_inner_size(LogicalSize::new(SOLO.0, SOLO.1))
            .with_min_inner_size(LogicalSize::new(440.0, 340.0))
            .with_decorations(false)
            .with_undecorated_shadow(true)
            .with_transparent(true)
            .with_background_color((0, 0, 0, 0))
            .with_visible(false)
            .with_focused(!in_background())
            .build(target);
        let Ok(window) = made else { return self.notice("Не удалось открыть диспетчер задач") };
        glass(&window);
        // Там, где его оставили в прошлый раз, если этот экран ещё подключён, а иначе посередине браузера
        let kept = self.store.get("tasks_at").and_then(|s| s.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))));
        let seen = |(x, y): (i32, i32)| unsafe { !MonitorFromPoint(POINT { x: x + 60, y: y + 20 }, MONITOR_DEFAULTTONULL).is_invalid() };
        let (x, y) = kept.filter(|p| !self.window.is_minimized() && seen(*p)).unwrap_or_else(|| {
            let at = self.window.outer_position().unwrap_or_default();
            (at.x + (size.width as i32 - (SOLO.0 * scale) as i32) / 2, at.y + ((size.height as i32 - (SOLO.1 * scale) as i32) / 2).max(0))
        });
        if in_background() {
            window.set_outer_position(PhysicalPosition::new(-8000, 1200));
            unsafe { SetWindowLongPtrW(hwnd(&window), GWL_EXSTYLE, GetWindowLongPtrW(hwnd(&window), GWL_EXSTYLE) | WS_EX_NOACTIVATE.0 as isize) };
        } else {
            window.set_outer_position(PhysicalPosition::new(x, y));
        }
        if webview::create_solo(&env, hwnd(&window), SHELL_HTML, &self.bus).is_ok() {
            self.solo = Some(Solo { window, view: None });
        }
    }

    fn solo_made(&mut self, made: windows::core::Result<ICoreWebView2Controller>) {
        let Ok(ctl) = made else {
            self.solo = None;
            return self.notice("Не удалось открыть диспетчер задач");
        };
        // Пока содержимое создавалось, окно могли закрыть или открыть заново
        let mut parent = HWND::default();
        let _ = unsafe { ctl.ParentWindow(&mut parent) };
        match (self.solo.as_mut().filter(|s| hwnd(&s.window) == parent), unsafe { ctl.CoreWebView2() }) {
            (Some(s), Ok(web)) => {
                s.view = Some(View { ctl, web });
                s.fit();
            }
            _ => {
                let _ = unsafe { ctl.Close() };
            }
        }
    }

    fn solo_event(&mut self, event: &WindowEvent) {
        let Some(s) = &self.solo else { return };
        match event {
            WindowEvent::CloseRequested => self.close_solo(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                s.fit();
                // Развернули обратно — замеры идут дальше
                self.tasks_at.get_or_insert_with(Instant::now);
            }
            WindowEvent::Moved(_) => {
                if let Some(v) = &s.view {
                    let _ = unsafe { v.ctl.NotifyParentWindowPositionChanged() };
                }
            }
            WindowEvent::Focused(true) => {
                if let Some(v) = s.view.as_ref().filter(|_| !in_background()) {
                    let _ = unsafe { v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
                }
            }
            _ => {}
        }
    }

    /// Просьбы из окна диспетчера. Остального, что умеет главное окно, ему нельзя
    fn solo_says(&mut self, m: &Value) {
        let Some(s) = &self.solo else { return };
        let id = m["id"].as_u64().unwrap_or(0);
        match m["t"].as_str().unwrap_or("") {
            "ready" => {
                s.window.set_visible(true);
                if let Some(v) = &s.view {
                    let _ = unsafe { v.ctl.SetIsVisible(true) };
                }
                if !in_background() {
                    s.window.set_focus();
                }
                self.push = true;
                self.tasks_at = Some(Instant::now());
            }
            "drag" => { let _ = s.window.drag_window(); }
            "resize" => { let _ = s.window.drag_resize_window(side(m["text"].as_str().unwrap_or(""))); }
            "min" => s.window.set_minimized(true),
            "quit" => self.close_solo(),
            "close" => self.close(id),
            "select" => {
                self.activate(id);
                self.unfold();
                if !in_background() {
                    self.window.set_focus();
                }
            }
            "nap" => {
                if self.active != Some(id) && self.beside != Some(id) {
                    if let Some(t) = self.tab_mut(id) {
                        t.nap();
                    }
                    self.push = true;
                    self.tasks_at = Some(Instant::now() + Duration::from_millis(400));
                }
            }
            _ => {}
        }
    }

    fn close_solo(&mut self) {
        let Some(s) = self.solo.take() else { return };
        if !in_background() && !s.window.is_minimized() && let Ok(at) = s.window.outer_position() {
            let _ = self.store.set("tasks_at", &format!("{},{}", at.x, at.y));
        }
        if let Some(v) = &s.view {
            let _ = unsafe { v.ctl.Close() };
        }
        self.tasks_at = None;
    }

    fn post_solo(&self, v: &Value) {
        if let Some(v2) = self.solo.as_ref().and_then(|s| s.view.as_ref()) {
            let _ = unsafe { v2.web.PostWebMessageAsJson(&HSTRING::from(v.to_string())) };
        }
    }

    fn ask_tasks(&mut self) {
        // Пока страницу диспетчера никто не видит, он ничего не тратит
        self.tasks_at = self.tasks_open().then(|| Instant::now() + Duration::from_millis(1500));
        if let Some(env) = self.env.as_ref().filter(|_| self.tasks_at.is_some())
            && tasks::ask(env, &self.bus).is_err()
        {
            self.show_tasks(&[]);
        }
    }

    fn show_tasks(&mut self, list: &[tasks::Proc]) {
        if !self.tasks_open() {
            return;
        }
        // Открытый код страницы — тоже расход этой вкладки
        let tabs: Vec<(u64, u32)> = self.tabs.iter().flat_map(|t| t.views().filter_map(|v| Some((t.id, tasks::frame_id(&v.web)?)))).collect();
        let shell: Vec<u32> = self.shell_ctl.iter().chain(self.solo.iter().filter_map(|s| s.view.as_ref())).filter_map(|s| tasks::frame_id(&s.web)).collect();
        let mut m = self.meter.sum(list, &tabs, &shell);
        m["t"] = "tasks".into();
        // Переключаться можно на любую, а усыпить — только ту, которой нет на экране
        m["here"] = json!([self.active, self.beside]);
        self.post_solo(&m);
    }

    /// Вкладка, которая открылась только ради файла, больше не нужна
    fn leave_empty(&mut self, id: u64) {
        let Some(web) = self.tab(id).and_then(|t| t.view.as_ref()).map(|v| &v.web) else { return };
        let at = text(|p| unsafe { web.Source(p) });
        if !(at.is_empty() || at == "about:blank") || flag(|p| unsafe { web.CanGoBack(p) }) {
            return;
        }
        if let Some(t) = self.tab_mut(id) {
            t.url.clear();
        }
        // Последняя вкладка уступает место стартовому экрану
        if self.tabs.len() == 1 {
            let private = self.tabs[0].private;
            let new = self.add_tab(String::new(), None, None);
            if let Some(t) = self.tab_mut(new) {
                t.private = private;
            }
            self.activate(new);
        }
        self.close_now(id);
    }

    fn downs_changed(&self) {
        self.downs.save(&self.store, self.settings.on("history"));
        self.show_downs(false, None);
    }

    /// Отдаёт интерфейсу список: `open` — открыть его, `end` — загрузка, которая только что закончилась
    fn show_downs(&self, open: bool, end: Option<Value>) {
        if open {
            self.focus_shell();
        }
        self.post(json!({"t": "downs", "list": self.downs.json(), "used": self.downs.used && !self.downs.is_empty(), "open": open, "end": end}));
    }

    fn down_action(&mut self, id: u64, what: &str) {
        match what {
            "list" => {
                self.downs.look();
                self.show_downs(true, None);
            }
            "open" | "folder" => match self.downs.file(id) {
                Some(path) => self.reveal_file(path, what == "folder"),
                None => {
                    self.notice("Этого файла на прежнем месте уже нет");
                    self.show_downs(false, None);
                }
            },
            "dir" => {
                let dir = self.shell_ctl.as_ref().map_or(String::new(), |s| profile::downloads(&s.web));
                self.reveal_file(dir, false);
            }
            "pause" | "resume" => self.downs.pause(id, what == "pause"),
            "cancel" => self.downs.cancel(id),
            "again" => {
                if let Some(url) = self.downs.again(id) {
                    self.downs_changed();
                    let tab = self.add_tab(url, None, self.active);
                    self.activate(tab);
                }
            }
            "drop" | "clear" => {
                self.downs.forget((what == "drop").then_some(id));
                self.downs_changed();
            }
            _ => {}
        }
    }

    /// Проверки ничего не открывают на чужом экране, а только говорят, что открыли бы
    fn reveal_file(&self, path: String, select: bool) {
        if in_background() {
            self.post(json!({"t": "ran", "path": path, "select": select}));
        } else {
            down::open(path, select);
        }
    }

    // ---- расширения из магазина

    /// Номер расширения, чья страница магазина открыта
    fn shop(&self) -> Option<&str> {
        self.active.and_then(|id| self.tab(id)).and_then(|t| crx::shop_id(&t.url))
    }

    fn from_store(&self, id: &str) -> bool {
        crx::is_id(id) && self.store.extension_dir(id).is_some_and(|d| Path::new(&d).parent() == Some(&self.packs))
    }

    fn fetch_pack(&mut self, id: String, update: bool) {
        if self.offer.as_ref().is_some_and(|p| p.id == id) {
            self.show_offer();
            return;
        }
        if self.fetching.is_some() {
            self.notice("Подожди, ещё скачивается предыдущее");
            return;
        }
        // Номер версии движка: от него зависит, какой пакет отдаст магазин
        let engine = self.env.as_ref().map_or(String::new(), |e| text(|p| unsafe { e.BrowserVersionString(p) }));
        let engine = engine.split(' ').next().unwrap_or("").to_owned();
        let (tx, rx) = channel();
        let (wake, root, key) = (self.bus.waker(), self.packs.clone(), id.clone());
        std::thread::spawn(move || {
            let _ = tx.send(crx::fetch(&key, &engine, &root, update));
            let _ = wake.send_event(());
        });
        self.fetching = Some((id, rx));
        self.push = true;
    }

    fn fetched(&mut self) {
        let Some(got) = self.fetching.as_ref().and_then(|(_, rx)| rx.try_recv().ok()) else { return };
        self.fetching = None;
        self.push = true;
        match got {
            Err(e) => self.notice(&format!("Расширение не скачалось: {e}")),
            Ok(p) => {
                let version = |dir: &str| profile::manifest(dir)["version"].clone();
                let same = p.update && self.store.extension_dir(&p.id).is_some_and(|d| version(&d) == version(&p.dir.to_string_lossy()));
                let here = p.update || self.shop() == Some(&p.id) || self.wanted.take_if(|w| *w == p.id).is_some();
                self.offer = (!same).then_some(p);
                self.sweep_packs();
                if same {
                    self.notice("Уже последняя версия");
                } else if here {
                    self.show_offer();
                }
            }
        }
    }

    /// Меню закрывается, когда интерфейс теряет фокус, поэтому сначала отдаём фокус ему
    fn focus_shell(&self) {
        if let Some(v) = self.shell_ctl.as_ref().filter(|_| !in_background()) {
            let _ = unsafe { v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
    }

    /// Просит интерфейс показать, что умеет скачанное расширение, и спросить согласия
    fn show_offer(&self) {
        let Some(p) = &self.offer else { return };
        self.focus_shell();
        self.post(json!({"t": "offer", "id": p.id, "update": p.update, "info": profile::manifest(&p.dir.to_string_lossy())}));
    }

    /// Удаляет из своей папки пакеты, которые никому больше не нужны
    fn sweep_packs(&self) {
        let known = self.store.extension_dirs();
        for e in std::fs::read_dir(&self.packs).into_iter().flatten().flatten() {
            let path = e.path();
            if !known.iter().any(|d| Path::new(d) == path) && ![&self.offer, &self.adding].into_iter().flatten().any(|p| p.dir == path) {
                let _ = std::fs::remove_dir_all(path);
            }
        }
    }

    fn notice(&self, text: &str) {
        self.post(json!({"t": "notice", "text": text}));
    }

    fn apply_settings(&mut self) {
        let secs = std::env::var("VIOLET_SLEEP_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(self.settings.num("sleep") * 60);
        self.sleep_after = (secs > 0).then(|| Duration::from_secs(secs));
        let dark = i32::from(!self.settings.light());
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd(&self.window), DWMWINDOWATTRIBUTE(20), (&raw const dark).cast(), 4);
        }
        if let Some(s) = &self.shell_ctl {
            let night = self.dark_on();
            let _ = profile::apply(&s.web, &self.settings, night);
            // У инкогнито свой профиль, настройки ему передаём отдельно
            for v in self.tabs.iter().filter(|t| t.private).filter_map(|t| t.view.as_ref()) {
                let _ = profile::apply(&v.web, &self.settings, night);
            }
        }
        self.sync_scripts();
        self.sync_dark();
    }

    /// Правила рекламы изменились: следующие страницы получат скрипты заново
    fn reset_ads(&self) {
        for t in &self.tabs {
            if let Some(v) = &t.view {
                self.ads.reset(&v.web, t.id);
            }
        }
    }

    /// Тёмный режим сайтов сейчас действует
    fn dark_on(&self) -> bool {
        match self.settings.str("dark") {
            "on" => true,
            "auto" => self.window.theme() == tao::window::Theme::Dark,
            _ => false,
        }
    }

    /// Передаёт вкладкам новые настройки тёмного режима: открытым страницам сразу, следующим — через скрипт
    fn sync_dark(&mut self) {
        let on = self.dark_on();
        let theme = json!({"brightness": self.settings.num("dark_bright"), "contrast": self.settings.num("dark_contrast"), "sepia": self.settings.num("dark_sepia")});
        let all: Vec<&String> = self.lit.iter().chain(&self.lit_private).collect();
        let calm = !self.motion();
        let cfg = [json!({"on": on, "skip": self.lit, "theme": theme, "calm": calm}), json!({"on": on, "skip": all, "theme": theme, "calm": calm})];
        if cfg != self.dark_cfg {
            self.dark_cfg = cfg;
            if on || self.dark_ver > 0 {
                self.dark_ver += 1;
                for id in self.tabs.iter().filter(|t| !t.asleep).map(|t| t.id).collect::<Vec<_>>() {
                    self.tell_dark(id, true);
                }
            }
        }
        let version = self.dark_ver;
        for t in &mut self.tabs {
            let Some(v) = &t.view else { continue };
            match &t.dark {
                Some((_, key)) if key.is_empty() => continue,
                Some((ver, key)) if !on || *ver != version => {
                    let _ = unsafe { v.web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(key)) };
                    t.dark = None;
                }
                _ => {}
            }
            if on && t.dark.is_none() && dark::add(&v.web, t.id, &self.dark_cfg[usize::from(t.private)], &self.bus, || {}).is_ok() {
                t.dark = Some((version, String::new()));
            }
        }
    }

    /// Сообщает открытой странице, какой ей быть
    fn tell_dark(&self, id: u64, open: bool) {
        if self.dark_ver > 0
            && let Some(t) = self.tab(id)
            && let Some(v) = &t.view
        {
            dark::tell(&v.web, &self.dark_cfg[usize::from(t.private)], open);
        }
    }

    fn post_page(&self, id: u64, m: &Value) {
        if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) {
            let _ = unsafe { v.web.PostWebMessageAsJson(&HSTRING::from(m.to_string())) };
        }
    }

    /// Обложка песни: скачиваем сами, без cookie. Адрес даёт страница, поэтому только https и только картинка
    fn fetch_art(&mut self, url: &str) {
        let allowed = url.starts_with("https://") || cfg!(debug_assertions) && url.starts_with("http://localhost:");
        if !allowed || self.arts.len() >= 4 {
            return self.post(json!({"t": "art", "text": url, "data": if url.starts_with("data:image/") { url } else { "" }}));
        }
        let ((tx, rx), wake, from) = (channel(), self.bus.waker(), url.to_owned());
        std::thread::spawn(move || {
            let _ = tx.send(crate::crx::get(&from, 3 << 20, "image/").ok());
            let _ = wake.send_event(());
        });
        self.arts.push((url.to_owned(), rx));
    }

    fn arts_came(&mut self) {
        let mut done = vec![];
        self.arts.retain(|(url, rx)| match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            got => { done.push((url.clone(), got.ok().flatten())); false }
        });
        for (url, data) in done {
            self.post(json!({"t": "art", "text": url, "data": data.map(|d| format!("data:image/png;base64,{}", webview::base64(&d)))}));
        }
    }

    /// Волна на вкладке: слушаем движок, только пока есть кому её показать
    fn hear(&mut self) {
        let want = self.engine != 0 && self.tabs.iter().any(Tab::sounds) && !self.window.is_minimized() && !self.fullscreen && self.motion();
        if want != self.ear.is_some() {
            let wake = self.bus.waker();
            self.ear = want.then(|| sound::Ear::open(self.engine, move || { let _ = wake.send_event(()); }));
        }
        if let Some(bands) = self.ear.as_ref().and_then(sound::Ear::heard) {
            self.post(json!({"t": "sound", "bands": bands}));
        }
    }

    /// Анимация включена и здесь, и в самой Windows
    fn motion(&self) -> bool {
        let mut on = windows::core::BOOL(1);
        let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        on.as_bool() && self.settings.on("motion")
    }

    fn animate_sites(&self) -> bool {
        self.motion() && self.settings.on("sites")
    }

    /// Подключает анимацию к открытым вкладкам или убирает её, как велит настройка
    fn sync_scripts(&mut self) {
        let (on, bus) = (self.animate_sites(), self.bus.clone());
        for t in &mut self.tabs {
            let Some(v) = &t.view else { continue };
            match &t.script {
                None if on => {
                    // Пустой ключ: подключение начато, ответ ещё не пришёл
                    t.script = webview::animate_sites(&v.web, t.id, &bus).is_ok().then(String::new);
                }
                Some(key) if !on && !key.is_empty() => {
                    let _ = unsafe { v.web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(key)) };
                    t.script = None;
                }
                _ => {}
            }
        }
    }

    fn post(&self, v: Value) {
        if let Some(s) = &self.shell_ctl {
            let _ = unsafe { s.web.PostWebMessageAsJson(&HSTRING::from(v.to_string())) };
        }
    }

    /// Ставит курсор в поле ввода: "url" — адресная строка, "find" — стартовый экран
    fn focus_field(&mut self, field: &str) {
        // Интерфейс должен сначала узнать, какая вкладка открыта, иначе выберет не то поле
        self.push_state();
        if let Some(v) = self.shell_ctl.as_ref().filter(|_| !in_background()) {
            let _ = unsafe { v.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
        self.post(json!({"t": "focus", "field": field}));
    }

    // ---- состояние

    fn tabs_json(&self) -> Vec<Value> {
        self.tabs
            .iter()
            .map(|t| json!({"id": t.id, "url": t.url, "title": t.title, "icon": t.icon, "loading": t.loading, "waiting": t.waiting, "blank": t.blank(), "inner": t.inner(), "closing": self.closing.is_some_and(|(id, _)| id == t.id), "private": t.private, "pinned": t.pinned, "muted": t.muted, "sound": t.sounds(), "played": t.played && t.view.is_some() && !t.asleep, "loud": t.loud, "spot": t.spot, "asks": self.asks.iter().any(|a| a.tab == t.id) || self.drafts.iter().any(|d| d.1 == t.id), "asleep": !t.inner() && (t.asleep || t.host.is_none())}))
            .collect()
    }

    fn push_state(&mut self) {
        self.push = false;
        let title = self.active.and_then(|id| self.tab(id)).map(|t| t.title.clone()).filter(|t| !t.is_empty());
        self.window.set_title(&title.map_or("Lumi".into(), |t| format!("{t} — Lumi")));
        let (back, forward) = self
            .active_web()
            .map_or((false, false), |w| unsafe { (flag(|p| w.CanGoBack(p)), flag(|p| w.CanGoForward(p))) });
        let current = self.active.and_then(|id| self.tab(id));
        let starred = current.is_some_and(|t| !t.inner() && self.store.is_bookmark(&t.url));
        let start = current.is_none_or(Tab::blank);
        let private = current.is_some_and(|t| t.private);
        let lit = current.filter(|t| !t.inner()).map(|t| input::host(&t.url)).is_some_and(|h| self.lit.iter().any(|l| l == h) || (private && self.lit_private.iter().any(|l| l == h)));
        let here = current.is_some_and(|t| !t.inner() && self.ads.allowed(&t.url, private));
        // Закладки со значками бывают тяжёлыми, поэтому отправляются отдельно и только после изменений
        if std::mem::take(&mut self.marks_new) {
            let list: Vec<Value> = self.store.bookmarks().into_iter().map(|[url, title, icon, folder]| json!({"url": url, "title": title, "icon": icon, "folder": folder})).collect();
            self.post(json!({"t": "marks", "list": list, "folders": self.store.folders()}));
        }
        let downloads = self.shell_ctl.as_ref().map_or(String::new(), |s| profile::downloads(&s.web));
        let top: Vec<Value> = if start && !private {
            // Значок мог ещё не сохраниться, но он есть у открытой вкладки того же сайта
            let tab_icon = |h: &str| self.tabs.iter().find(|t| input::host(&t.url) == h && !t.icon.is_empty()).map_or(String::new(), |t| t.icon.clone());
            self.store.frequent(24).into_iter().map(|[url, host, icon]| json!({"icon": if icon.is_empty() { tab_icon(&host) } else { icon }, "url": url, "title": host})).collect()
        } else {
            vec![]
        };
        let mut closed: Vec<&SavedTab> = vec![];
        for t in self.closed.iter().rev().filter(|t| start && !private && t.url.starts_with("http") && !input::is_search(&t.url)) {
            if closed.len() < 3 && !closed.iter().any(|c| c.url == t.url) && !self.tabs.iter().any(|o| o.url == t.url) {
                closed.push(t);
            }
        }
        let closed: Vec<Value> = closed.into_iter().map(|t| json!({"url": t.url, "title": t.title, "icon": t.icon})).collect();
        let shop = self.shop().map(|id| {
            let step = if self.fetching.as_ref().is_some_and(|(f, _)| f == id) { "load" } else if self.extensions.iter().any(|e| e.id == id) { "have" } else { "get" };
            json!({"id": id, "step": step})
        });
        let ads = json!({
            "n": self.active.map_or(0, |id| self.ads.blocked(id)), "here": here, "cuts": self.active.and_then(|id| self.tab(id)).map_or(0, |t| t.clip.1.len()), "free": self.ads.free(),
            "ready": self.ads.ready(), "busy": self.ads.busy.get(), "failed": self.ads.failed.get(), "age": self.ads.updated().map(|a| a.as_secs() / 3600),
        });
        let draft = self.drafts.iter().find(|d| Some(d.1) == self.active).and_then(|d| {
            Some(json!({"n": d.0, "kind": "draft", "from": input::host(&self.tab(d.1)?.url), "open": d.2}))
        });
        let ask = draft.or_else(|| self.asks.iter().find(|a| Some(a.tab) == self.active).map(|a| {
            let mut v = a.json();
            v["many"] = (a.chatter() && self.tab(a.tab).is_some_and(|t| t.talks > 2)).into();
            v
        })).or_else(|| {
            let o = self.offers.iter().find(|o| Some(o.tab) == self.active)?;
            Some(json!({"n": o.n, "kind": "save", "from": o.typed.site, "text": o.typed.user, "known": o.known}))
        });
        let zoom = self.active.and_then(|id| self.tab(id)).and_then(|t| t.view.as_ref()).map_or(100, |v| (factor(v) * 100.0).round() as i32);
        let fresh = json!({"on": update::source().is_some(), "ready": self.fresh.as_ref().map(|r| &r.version), "busy": self.looking.is_some(), "say": self.looked});
        let pairs: Vec<Value> = self.pairs.iter().map(|p| json!([p.left, p.right, p.part])).collect();
        if self.solo.is_some() {
            self.post_solo(&json!({"t": "state", "solid": self.solid, "settings": self.settings.json(), "tabs": self.tabs_json()}));
        }
        self.post(json!({
            "pairs": pairs, "beside": self.beside.filter(|_| !self.fullscreen), "grab": self.grab.is_some(), "ask": ask, "zoom": zoom, "rights": self.rights, "home": self.home, "fresh": fresh, "ads": ads, "t": "state", "solid": self.solid, "dark": self.dark_on(), "lit": lit, "bright": self.lit, "otp": self.otp.names(), "passes": self.passes.names(), "pass_never": self.passes.never, "otp_lock": self.otp.lock, "otp_saved": self.otp.saved, "shop": shop, "tabs": self.tabs_json(), "desk": self.desk, "active": self.active, "back": back, "forward": forward,
            "maximized": self.window.is_maximized(), "top": top, "tiles": if start { self.tiles() } else { vec![] }, "closed": closed, "bar": self.bar(), "reopen": !self.closed.is_empty(), "starred": starred,
            "settings": self.settings.json(), "extensions": self.extensions_json, "downloads": downloads, "version": env!("CARGO_PKG_VERSION"),
        }));
    }

    fn tick(&mut self) {
        self.update_tick();
        if self.unsaved.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) {
            self.save();
        }
        if self.ads.stale() && !in_background() {
            self.ads.update(&self.bus, false);
        }
        let Some(after) = self.sleep_after else { return };
        if self.checked.elapsed() < after.min(Duration::from_secs(30)) {
            return;
        }
        self.checked = Instant::now();
        let (active, beside) = (self.active, self.beside);
        for t in &mut self.tabs {
            let Some(v) = &t.view else { continue };
            if Some(t.id) == active || Some(t.id) == beside || t.tools.is_some() || t.asleep || t.loading || self.asks.iter().any(|a| a.tab == t.id) || self.floating == Some(t.id) || self.downs.holds(t.id) || t.seen.elapsed() < after {
                continue;
            }
            // Вкладку со звуком не усыпляем
            if v.web.cast::<ICoreWebView2_8>().is_ok_and(|w| flag(|p| unsafe { w.IsDocumentPlayingAudio(p) })) {
                continue;
            }
            if t.nap() {
                self.push = true;
            }
        }
    }

    fn save(&mut self) {
        self.unsaved = None;
        // Пустые вкладки и страницы самого браузера не сохраняем, поэтому номер активной считаем без них
        let active = self.tabs[..self.index().unwrap_or(0)].iter().filter(|t| !t.inner() && !t.private).count();
        let tabs: Vec<SavedTab> = self
            .tabs
            .iter()
            .filter(|t| !t.inner() && !t.private)
            .map(|t| SavedTab { url: t.url.clone(), title: t.title.clone(), icon: t.icon.clone(), pinned: t.pinned })
            .collect();
        let _ = self.store.save_session(&tabs, active);
        let at = |id: u64| self.tabs.iter().filter(|t| !t.inner() && !t.private).position(|t| t.id == id);
        let pairs: Vec<Value> = self.pairs.iter().filter_map(|p| Some(json!([at(p.left)?, at(p.right)?, p.part]))).collect();
        let _ = self.store.set("pairs", &Value::from(pairs).to_string());
        let spots: Vec<Value> = self.tabs.iter().filter_map(|t| Some(json!([at(t.id)?, t.spot?.0, t.spot?.1]))).collect();
        let _ = self.store.set("spots", &Value::from(spots).to_string());
        // Закрытые вкладки — тоже история: без неё не храним
        let keep = if self.settings.on("history") { self.closed.len().saturating_sub(10) } else { self.closed.len() };
        let closed: Vec<Value> = self.closed[keep..].iter().map(|t| json!({"url": t.url, "title": t.title, "icon": t.icon})).collect();
        let _ = self.store.set("closed", &Value::from(closed).to_string());
        let maximized = self.window.is_maximized();
        let _ = self.store.set("maximized", if maximized { "1" } else { "0" });
        if !maximized && !self.fullscreen && !self.window.is_minimized() {
            let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
            let _ = self.store.set("size", &format!("{}x{}", s.width, s.height));
        }
    }

    fn shutdown(&mut self) {
        self.close_solo();
        self.save();
        self.downs.save(&self.store, self.settings.on("history"));
        self.window.set_visible(false);
        self.asks.clear();
        for p in self.parked.drain(..) {
            let _ = unsafe { p.view.ctl.Close() };
        }
        for t in self.tabs.drain(..) {
            if let Some(t) = &t.tools {
                t.shut();
            }
            if let Some(v) = t.view {
                let _ = unsafe { v.ctl.Close() };
            }
        }
    }
}
