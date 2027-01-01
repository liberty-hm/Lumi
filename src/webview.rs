//! Тонкая обёртка над WebView2: создание движка, интерфейса и страниц.
//! Обработчики ничего не решают сами, а только кладут событие в очередь `Bus`.
use std::{cell::{Cell, RefCell}, collections::VecDeque, path::Path, rc::Rc};

use crate::{ads::Ads, tools::What};
use tao::event_loop::EventLoopProxy;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        System::Com::{IStream, STREAM_SEEK_SET},
        UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT},
        UI::Shell::SHCreateMemStream,
        UI::WindowsAndMessaging::{EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOPMOST},
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result, w},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shortcut {
    Desk,
    Tasks,
    NewTab,
    Address,
    CloseTab,
    ReopenTab,
    Private,
    Find,
    FindNext(bool),
    Zoom(i8),
    Downloads,
    Cycle(isize),
    Jump(usize),
    Reload,
    Back,
    Forward,
    Fullscreen,
    Settings,
    History,
    Bookmark,
    Bookmarks,
    BookmarkBar,
    Tools(What),
    Escape,
}

/// Окно, которое страница попросила открыть: WebView2 ждёт, пока мы отдадим ему вкладку.
pub struct Popup {
    pub args: ICoreWebView2NewWindowRequestedEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

pub enum Ev {
    Env(Result<ICoreWebView2Environment>),
    Shell(Result<ICoreWebView2Controller>),
    /// Окно диспетчера задач: его содержимое готово и что оно говорит
    SoloMade(Result<ICoreWebView2Controller>),
    Solo(String),
    Page(u64, Result<ICoreWebView2Controller>),
    Message(String),
    Key(Shortcut),
    Changed(u64),
    /// Вкладка и номер перехода
    Started(u64, u64),
    /// Пришёл документ этого перехода
    Arrived(u64, u64),
    Finished(u64, u64, bool),
    Icon(u64, String),
    /// `asked` — страница открыла его в ответ на щелчок или клавишу
    Popup { opener: u64, background: bool, asked: bool, popup: Popup },
    Fullscreen(u64, bool),
    /// Страница получила клавиатуру
    Focused(u64),
    Close(u64),
    Extensions(Vec<crate::profile::Extension>),
    ExtensionAdded(crate::profile::Extension, String),
    Notice(String),
    /// Всплывающее окно расширения и его номер
    Bubble(u64, crate::bubble::Say),
    /// Инструменты разработчика и номер их панели
    Tools(u64, crate::tools::Say),
    /// Процессы движка для диспетчера задач
    Procs(Vec<crate::tasks::Proc>),
    /// Показать код элемента этой вкладки
    Inspect(u64, What),
    /// Содержимое страницы уже есть, хотя картинки и реклама могут ещё догружаться
    Content(u64),
    /// Страница нарисовала начало анимации, её можно показывать
    Painted(u64),
    /// На странице магазина нажали «Установить» (`true`) или «Удалить»
    Store(u64, bool),
    /// Скрипт тёмного режима подключён к вкладке: её номер и ключ
    Dark(u64, String),
    /// Процесс страницы упал
    Crashed(u64),
    /// Вкладка, адрес страницы и что она сообщила о входе
    Login(u64, String, String),
    /// Есть ли на новой странице поле пароля
    LoginLeft(u64, bool),
    /// Перевести выделенное на этой вкладке
    /// Что играет на вкладке (ответ `play`)
    Play(u64, serde_json::Value),
    /// Вкладка заиграла или замолчала
    Sound(u64, bool),
    Translate(u64, String),
    /// Видео вкладки ушло в окошко (`on`) или его там больше нет; `tab` — просили вернуться на вкладку
    Floated(u64, String),
    /// Что с окошком поверх остальных: "on", "left" (закрылось), "tab" (видео играет дальше), "off"
    Pip(u64, String),
    /// Щёлкнули по странице: сайт ссылки под мышью или пусто
    Clicked(u64, String),
    /// Кадр живой карточки и его номер для ответа
    Live(u64, String, i64),
    /// Есть ли на вкладке недописанный текст
    Draft(u64, bool),
    /// Выделено для копирования: вкладка, какой это был раз и текст; `None` — выделить здесь нельзя
    Grabbed(u64, u64, String),
    /// Чем кончилась вставка пароля
    Logged(String),
    /// Сайт спрашивает, и страница ждёт ответа
    Ask(crate::asks::Ask),
    /// Что сайтам разрешено и запрещено
    Rights(serde_json::Value),
    /// Вкладка, сколько найдено на странице и какое по счёту выделено
    Found(u64, i32, i32),
    /// На вкладке сменился масштаб
    Zoom(u64),
    /// Ссылка из другой программы
    Link(String),
    /// Загрузка файла
    Down(crate::down::Say),
    /// Упал процесс интерфейса, он уже загружается заново
    ShellBack,
    /// Упал сам движок: ни одно окно больше не оживёт
    Dead,
    /// Блокировщик остановил рекламу на этой вкладке
    Blocked(u64),
    /// Странице нужен стиль с чужого адреса: `номер:адрес`
    Css(u64, String),
    /// Код входа вставлен на страницу этого сайта (`true`) или поле не нашлось
    Filled(u64, String, bool),
    /// Библиотека чтения QR загружена в интерфейс
    QrReady,
    /// Снимок открытой страницы для чтения QR
    /// Снимок страницы и место на нём, если нужно прочитать только его
    Shot(String, serde_json::Value),
    /// Снимок вкладки для стола
    Card(u64, String),
    /// Скрипт анимации подключён к вкладке: её номер и ключ, по которому его можно убрать
    Script(u64, String),
}

#[derive(Clone)]
pub struct Bus {
    queue: Rc<RefCell<VecDeque<Ev>>>,
    proxy: EventLoopProxy<()>,
}

impl Bus {
    pub fn new(proxy: EventLoopProxy<()>) -> Self {
        Self { queue: Default::default(), proxy }
    }
    /// Будит цикл событий из другого потока
    pub fn waker(&self) -> EventLoopProxy<()> {
        self.proxy.clone()
    }
    pub fn send(&self, ev: Ev) {
        self.queue.borrow_mut().push_back(ev);
        let _ = self.proxy.send_event(());
    }
    pub fn next(&self) -> Option<Ev> {
        self.queue.borrow_mut().pop_front()
    }
}

pub fn text(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    match f(&mut p) {
        Ok(()) => take_pwstr(p),
        Err(_) => String::new(),
    }
}

pub fn flag(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}

fn some<T>(r: Result<()>, v: Option<T>) -> Result<T> {
    r.and_then(|()| v.ok_or_else(windows::core::Error::empty))
}

pub fn create_env(dir: &Path, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, env| {
        bus.send(Ev::Env(some(r, env)));
        Ok(())
    }));
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe { options.set_are_browser_extensions_enabled(true) };
    // Порт для автоматических проверок; в релизной сборке его открыть нельзя
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("VIOLET_DEBUG_PORT") {
        unsafe { options.set_additional_browser_arguments(format!("--remote-debugging-port={port}")) };
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(dir), &options, &done) }
}

pub fn create(env: &ICoreWebView2Environment, hwnd: HWND, private: bool, done: impl FnOnce(Result<ICoreWebView2Controller>) + 'static) -> Result<()> {
    let h = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
        done(some(r, c));
        Ok(())
    }));
    unsafe {
        if !private {
            return env.CreateCoreWebView2Controller(hwnd, &h);
        }
        // Не получилось включить инкогнито — это ошибка, а не повод открыть обычную вкладку
        let env = env.cast::<ICoreWebView2Environment10>()?;
        let options = env.CreateCoreWebView2ControllerOptions()?;
        options.SetIsInPrivateModeEnabled(true)?;
        env.CreateCoreWebView2ControllerWithOptions(hwnd, &options, &h)
    }
}

pub fn create_shell(env: &ICoreWebView2Environment, hwnd: HWND, html: &'static str, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    create(env, hwnd, false, move |c| {
        let c = c.and_then(|c| {
            keys(&c, &bus)?;
            let b = bus.clone();
            setup_shell(&c, HSTRING::from(html), &bus, Ev::Message, move || b.send(Ev::ShellBack)).map(|()| c)
        });
        bus.send(Ev::Shell(c));
    })
}

/// Тот же интерфейс, но в отдельном окне: в нём только диспетчер задач. Клавиши браузера там не действуют
pub fn create_solo(env: &ICoreWebView2Environment, hwnd: HWND, html: &str, bus: &Bus) -> Result<()> {
    let (bus, html) = (bus.clone(), HSTRING::from(html.replacen("<html ", "<html class=\"solo\" ", 1)));
    create(env, hwnd, false, move |c| {
        let c = c.and_then(|c| setup_shell(&c, html, &bus, Ev::Solo, || {}).map(|()| c));
        bus.send(Ev::SoloMade(c));
    })
}

const STORE_JS: &str = include_str!("../ui/store.js");
const SITE_JS: &str = include_str!("../ui/site.js");

/// Текст функции из файла без пояснений в его начале
pub fn script(file: &str) -> String {
    file.lines().filter(|l| !l.starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// Скрипт `site.js` как готовый вызов
fn site_js(mode: &str) -> HSTRING {
    let function = script(SITE_JS);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    HSTRING::from(format!("({})(\"{mode}\", {now})", function.trim()))
}

/// Подключает анимацию ко всем следующим страницам вкладки
pub fn animate_sites(web: &ICoreWebView2, id: u64, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, key| {
        bus.send(Ev::Script(id, key));
        Ok(())
    }));
    unsafe { web.AddScriptToExecuteOnDocumentCreated(&site_js("open"), &done) }
}

/// Проигрывает анимацию на открытой странице: "again" — появление, "close" — уход, "open" — страница только начала загружаться
pub fn animate_now(web: &ICoreWebView2, mode: &str) -> Result<()> {
    unsafe { web.ExecuteScript(&site_js(mode), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())))) }
}

pub fn create_page(env: &ICoreWebView2Environment, hwnd: HWND, id: u64, private: bool, ads: &Rc<Ads>, bus: &Bus) -> Result<()> {
    let (bus, ads, own) = (bus.clone(), ads.clone(), env.clone());
    create(env, hwnd, private, move |c| {
        let c = c.and_then(|c| {
            unsafe { ads.attach(&own, &c.CoreWebView2()?, id, private, &bus)? };
            setup_page(&c, id, private, &ads, &bus).map(|()| c)
        });
        bus.send(Ev::Page(id, c));
    })
}

/// Сообщает о падениях движка; `gone` — упал процесс самой страницы
fn guard(w: &ICoreWebView2, bus: &Bus, mut gone: impl FnMut(&ICoreWebView2) + 'static) -> Result<()> {
    let (b, mut tok) = (bus.clone(), 0i64);
    let h = ProcessFailedEventHandler::create(Box::new(move |w, a| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
        if let (Some(w), Some(a)) = (w, a) {
            unsafe { a.ProcessFailedKind(&mut kind)? };
            match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => b.send(Ev::Dead),
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => gone(&w),
                _ => {}
            }
        }
        Ok(())
    }));
    unsafe { w.add_ProcessFailed(&h, &mut tok) }
}

/// `say` — каким событием приходят слова интерфейса, `back` — он упал и загружен заново
fn setup_shell(c: &ICoreWebView2Controller, html: HSTRING, bus: &Bus, say: fn(String) -> Ev, back: impl Fn() + 'static) -> Result<()> {
    let mut tok = 0i64;
    unsafe {
        // Прозрачный фон: сквозь интерфейс видно «стекло» окна
        c.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
        let w = c.CoreWebView2()?;
        let s = w.Settings()?;
        // Контекстное меню нужно полям ввода («Вставить»); в остальных местах его отменяет shell.ts
        s.SetIsStatusBarEnabled(false)?;
        s.SetIsZoomControlEnabled(false)?;
        s.SetAreDevToolsEnabled(false)?;
        s.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;

        // Интерфейс никуда не переходит: первая загрузка наша, остальное отменяем
        let loaded = Rc::new(Cell::new(false));
        let (again, page) = (loaded.clone(), html.clone());
        guard(&w, bus, move |w| {
            again.set(false);
            let _ = w.NavigateToString(&page);
            back();
        })?;
        w.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, a| {
                if loaded.replace(true)
                    && let Some(a) = a
                {
                    a.SetCancel(true)?;
                }
                Ok(())
            })),
            &mut tok,
        )?;
        let b = bus.clone();
        w.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    b.send(say(text(|p| a.TryGetWebMessageAsString(p))));
                }
                Ok(())
            })),
            &mut tok,
        )?;
        w.NavigateToString(&html)
    }
}

fn number(get: impl FnOnce(*mut u64) -> Result<()>) -> u64 {
    let mut n = 0;
    let _ = get(&mut n);
    n
}

fn setup_page(c: &ICoreWebView2Controller, id: u64, private: bool, ads: &Rc<Ads>, bus: &Bus) -> Result<()> {
    let mut tok = 0i64;
    unsafe {
        keys(c, bus)?;
        let w = c.CoreWebView2()?;
        let b = bus.clone();
        guard(&w, bus, move |_| b.send(Ev::Crashed(id)))?;
        crate::down::watch(&w, id, private, bus)?;
        crate::asks::watch(&w, id, bus)?;
        // Пароли хранит сам Lumi, а подсказки движка легли бы поверх наших
        let own = w.Settings()?.cast::<ICoreWebView2Settings4>()?;
        own.SetIsPasswordAutosaveEnabled(false)?;
        own.SetIsGeneralAutofillEnabled(false)?;
        let (b, f) = (bus.clone(), bus.clone());
        c.add_GotFocus(&FocusChangedEventHandler::create(Box::new(move |_, _| { f.send(Ev::Focused(id)); Ok(()) })), &mut tok)?;
        c.add_ZoomFactorChanged(&ZoomFactorChangedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Zoom(id)); Ok(()) })), &mut tok)?;
        w.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(format!("if (window === top) {}()", play_js())), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        w.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script(include_str!("../ui/draft.js"))), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        for js in [include_str!("../ui/pipsay.js"), include_str!("../ui/clicks.js")] {
            w.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script(js)), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        }
        let b = bus.clone();
        w.cast::<ICoreWebView2_4>()?.add_FrameCreated(&FrameCreatedEventHandler::create(Box::new(move |_, a| {
            if let Some(f) = a.and_then(|a| a.Frame().ok()) {
                let _ = frame_says(&f, id, &b);
            }
            Ok(())
        })), &mut tok)?;
        w.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(STORE_JS), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;

        w.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(format!("if (window === top && window.chrome?.webview) ({})(chrome.webview.postMessage.bind(chrome.webview))", script(include_str!("../ui/pass.js")).trim())), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;

        let b = bus.clone();
        w.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Changed(id)); Ok(()) })), &mut tok)?;
        let b = bus.clone();
        w.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Changed(id)); Ok(()) })), &mut tok)?;
        let b = bus.clone();
        w.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Changed(id)); Ok(()) })), &mut tok)?;
        let b = bus.clone();
        w.cast::<ICoreWebView2_8>()?.add_IsDocumentPlayingAudioChanged(
            &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| {
                let on = w.and_then(|w| w.cast::<ICoreWebView2_8>().ok()).is_some_and(|w| flag(|p| w.IsDocumentPlayingAudio(p)));
                b.send(Ev::Sound(id, on));
                Ok(())
            })),
            &mut tok,
        )?;
        // Переходы, которые остановил блокировщик, чтобы подключить скрипты: сразу за ними начнутся такие же
        let stopped = Rc::new(RefCell::new(vec![]));
        let (b, skip) = (bus.clone(), stopped.clone());
        w.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, a| {
            if let Some(a) = a.as_ref().filter(|a| flag(|p| a.Cancel(p))) {
                skip.borrow_mut().push(number(|p| a.NavigationId(p)));
                return Ok(());
            }
            b.send(Ev::Started(id, a.map_or(0, |a| number(|p| a.NavigationId(p)))));
            Ok(())
        })), &mut tok)?;
        let b = bus.clone();
        w.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |_, a| {
            b.send(Ev::Arrived(id, a.map_or(0, |a| number(|p| a.NavigationId(p)))));
            Ok(())
        })), &mut tok)?;
        let b = bus.clone();
        w.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                let nav = a.as_ref().map_or(0, |a| number(|p| a.NavigationId(p)));
                if stopped.borrow().contains(&nav) {
                    stopped.borrow_mut().retain(|n| *n != nav);
                    return Ok(());
                }
                b.send(Ev::Finished(id, nav, a.is_some_and(|a| flag(|p| a.IsSuccess(p)))));
                Ok(())
            })),
            &mut tok,
        )?;
        let b = bus.clone();
        w.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
                // Сообщение может прислать и сам сайт; оно лишь ускоряет показ его же вкладки или открывает меню с вопросом
                let from = a.as_ref().map(|a| text(|p| a.Source(p))).unwrap_or_default();
                match a.map(|a| text(|p| a.TryGetWebMessageAsString(p))).as_deref() {
                    Some(m) if m.starts_with("violet:click:") => b.send(Ev::Clicked(id, m["violet:click:".len()..].to_owned())),
                    Some(m) if m.starts_with("violet:pip:") => b.send(Ev::Pip(id, m["violet:pip:".len()..].to_owned())),
                    Some("violet:painted") => b.send(Ev::Painted(id)),
                    Some("violet:install") => b.send(Ev::Store(id, true)),
                    Some("violet:uninstall") => b.send(Ev::Store(id, false)),
                    Some(m) if m.starts_with("violet:login:") && m.len() < 8000 => b.send(Ev::Login(id, from, m["violet:login:".len()..].to_owned())),
                    Some(m) if m.starts_with("violet:css:") => b.send(Ev::Css(id, m["violet:css:".len()..].to_owned())),
                    _ => {}
                }
                Ok(())
            })),
            &mut tok,
        )?;
        let b = bus.clone();
        w.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Content(id)); Ok(()) })), &mut tok)?;
        let b = bus.clone();
        w.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Close(id)); Ok(()) })), &mut tok)?;
        let b = bus.clone();
        w.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    b.send(Ev::Fullscreen(id, flag(|p| w.ContainsFullScreenElement(p))));
                }
                Ok(())
            })),
            &mut tok,
        )?;
        let (b, ads) = (bus.clone(), ads.clone());
        w.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // Рекламное окно не открываем вовсе
                if ads.popup(id, &text(|p| args.Uri(p))) {
                    return args.SetHandled(true);
                }
                let deferral = args.GetDeferral()?;
                let asked = flag(|p| args.IsUserInitiated(p));
                b.send(Ev::Popup { opener: id, background: down(VK_CONTROL.0), asked, popup: Popup { args, deferral } });
                Ok(())
            })),
            &mut tok,
        )?;
        let b = bus.clone();
        w.cast::<ICoreWebView2_15>()?.add_FaviconChanged(
            &FaviconChangedEventHandler::create(Box::new(move |w, _| {
                let Some(w) = w else { return Ok(()) };
                let b = b.clone();
                w.cast::<ICoreWebView2_15>()?.GetFavicon(
                    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                    &GetFaviconCompletedHandler::create(Box::new(move |_, stream| {
                        b.send(Ev::Icon(id, stream.map(|s| data_uri(&s)).unwrap_or_default()));
                        Ok(())
                    })),
                )
            })),
            &mut tok,
        )
    }
}

pub fn down_ctrl() -> bool {
    down(VK_CONTROL.0)
}

fn down(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

pub fn keys(c: &ICoreWebView2Controller, bus: &Bus) -> Result<()> {
    keys_if(c, bus, |_| true)
}

/// У инструментов разработчика много своих клавиш, поэтому забираем только управление вкладками
pub fn tool_keys(c: &ICoreWebView2Controller, bus: &Bus) -> Result<()> {
    use Shortcut::*;
    keys_if(c, bus, |s| matches!(s, NewTab | CloseTab | ReopenTab | Private | Cycle(_) | Jump(_) | Fullscreen | Tools(What::Open)))
}

fn keys_if(c: &ICoreWebView2Controller, bus: &Bus, ours: fn(Shortcut) -> bool) -> Result<()> {
    let bus = bus.clone();
    let h = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        let (mut kind, mut vk) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0u32);
        unsafe {
            a.KeyEventKind(&mut kind)?;
            a.VirtualKey(&mut vk)?;
        }
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
            return Ok(());
        }
        // Esc нужен и страницам, поэтому его только замечаем
        if vk == 0x1B {
            if !ours(Shortcut::Escape) {
                return Ok(());
            }
            bus.send(Ev::Key(Shortcut::Escape));
            return Ok(());
        }
        if let Some(s) = shortcut(vk, down(VK_CONTROL.0), down(VK_SHIFT.0), down(VK_MENU.0)).filter(|s| ours(*s)) {
            unsafe { a.SetHandled(true)? };
            bus.send(Ev::Key(s));
        }
        Ok(())
    }));
    let mut tok = 0i64;
    unsafe { c.add_AcceleratorKeyPressed(&h, &mut tok) }
}

fn shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Shortcut> {
    use Shortcut::*;
    Some(match (vk, ctrl, shift, alt) {
        (0x54 | 0x4B, true, false, false) => NewTab, // T, K
        (0x4C, true, false, false) | (0x75, false, false, false) => Address, // L, F6
        (0x46, true, false, false) => Find, // F
        (0x72, false, _, false) | (0x47, true, _, false) => FindNext(!shift), // F3, G
        (0xBB | 0x6B, true, _, false) => Zoom(1), // плюс
        (0xBD | 0x6D, true, _, false) => Zoom(-1),
        (0x30 | 0x60, true, false, false) => Zoom(0),
        (0x57, true, false, false) => CloseTab,      // W
        (0x4E, true, true, false) => Private, // Shift+N
        (0x54, true, true, false) => ReopenTab, // Shift+T
        (0x09, true, _, false) => Cycle(if shift { -1 } else { 1 }),
        (0x22, true, false, false) => Cycle(1),
        (0x21, true, false, false) => Cycle(-1),
        (0x31..=0x39, true, false, false) => Jump((vk - 0x31) as usize),
        (0x52, true, _, false) | (0x74, _, _, false) => Reload,
        (0x25, false, false, true) => Back,
        (0x27, false, false, true) => Forward,
        (0x7A, false, false, false) => Fullscreen,
        (0xBC, true, false, false) => Settings, // запятая
        (0x48, true, false, false) => History,
        (0x1B, false, true, false) => Tasks, // Shift+Esc
        (0x51, true, false, false) => Desk, // Q
        (0x4A, true, false, false) => Downloads, // J
        (0x44, true, false, false) => Bookmark,
        (0x4F, true, true, false) => Bookmarks, // O
        (0x42, true, true, false) => BookmarkBar, // B
        (0x7B, false, false, false) | (0x49, true, true, false) => Tools(What::Open), // F12, I
        (0x43, true, true, false) => Tools(What::Pick),    // C
        (0x4A, true, true, false) => Tools(What::Console), // J
        _ => return None,
    })
}

pub fn run_script(web: &ICoreWebView2, js: &str, then: impl FnOnce() + 'static) -> Result<()> {
    unsafe { web.ExecuteScript(&HSTRING::from(js), &ExecuteScriptCompletedHandler::create(Box::new(move |_, _| { then(); Ok(()) }))) }
}

fn play_js() -> String {
    format!("({})", script(include_str!("../ui/play.js")).trim())
}

/// Просьба к пульту страницы: пауза, следующая, громкость. Ответом приходит, что играет теперь
pub fn play(web: &ICoreWebView2, id: u64, what: &str, value: f64, bus: &Bus) {
    let bus = bus.clone();
    let js = format!("{}({}, {value})", play_js(), serde_json::json!(what));
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, r| {
        bus.send(Ev::Play(id, serde_json::from_str(&r).unwrap_or_default()));
        Ok(())
    }));
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(js), &done) };
}

/// Слушает встроенные рамки страницы: их сообщения приходят отдельно
fn frame_says(f: &ICoreWebView2Frame, id: u64, bus: &Bus) -> Result<()> {
    let mut tok = 0i64;
    let b = bus.clone();
    unsafe {
        f.cast::<ICoreWebView2Frame2>()?.add_WebMessageReceived(&FrameWebMessageReceivedEventHandler::create(Box::new(move |_, a| {
            let m = a.map(|a| text(|p| a.TryGetWebMessageAsString(p))).unwrap_or_default();
            if let Some(m) = m.strip_prefix("violet:pip:") {
                b.send(Ev::Pip(id, m.to_owned()));
            } else if let Some(m) = m.strip_prefix("violet:click:") {
                b.send(Ev::Clicked(id, m.to_owned()));
            }
            Ok(())
        })), &mut tok)?;
        // Рамки внутри рамок умеет замечать только новый движок
        if let Ok(f) = f.cast::<ICoreWebView2Frame7>() {
            let b = bus.clone();
            f.add_FrameCreated(&FrameChildFrameCreatedEventHandler::create(Box::new(move |_, a| {
                if let Some(f) = a.and_then(|a| a.Frame().ok()) {
                    let _ = frame_says(&f, id, &b);
                }
                Ok(())
            })), &mut tok)?;
        }
    }
    Ok(())
}

/// Где на экране окошко с видео, которое держит движок
pub fn pip_place(web: &ICoreWebView2) -> Option<RECT> {
    struct Look(u32, Option<RECT>);
    extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let look = unsafe { &mut *(l.0 as *mut Look) };
        unsafe {
            let (mut pid, mut r, mut name) = (0u32, RECT::default(), [0u16; 32]);
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == look.0 && IsWindowVisible(h).as_bool() && GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0 {
                let n = GetClassNameW(h, &mut name) as usize;
                // Подсказки и списки движка тоже поверх всего, но окошко с видео крупнее и с заголовком
                if String::from_utf16_lossy(&name[..n]) == "Chrome_WidgetWin_1" && GetWindowTextLengthW(h) > 0 && GetWindowRect(h, &mut r).is_ok() {
                    look.1 = Some(r);
                    return false.into();
                }
            }
        }
        true.into()
    }
    let mut look = Look(0, None);
    unsafe {
        web.BrowserProcessId(&mut look.0).ok()?;
        let _ = EnumWindows(Some(each), LPARAM(&raw mut look as isize));
    }
    look.1
}

/// Видео уходит в окошко ("go") или возвращается ("back")
pub fn float(web: &ICoreWebView2, id: u64, ask: &'static str, bus: &Bus) {
    let bus = bus.clone();
    let js = format!("({})({})", script(include_str!("../ui/floatin.js")).trim(), serde_json::json!(ask));
    crate::bubble::ask(web, "", "Runtime.evaluate", &serde_json::json!({"expression": js, "userGesture": ask == "go", "awaitPromise": true, "returnByValue": true}), move |v| {
        if ask != "back" {
            bus.send(Ev::Floated(id, v["result"]["value"].as_str().unwrap_or("").to_owned()));
        }
    });
}

/// Спрашивает страницу и её рамки, не остался ли там недописанный текст
pub fn draft(web: &ICoreWebView2, id: u64, bus: &Bus) {
    let bus = bus.clone();
    let js = r#"(() => { const key = Symbol.for("lumi.draft"), look = (w) => { try { return !!w[key]?.() || Array.from(w).some(look); } catch { return false; } }; return look(window); })()"#;
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, r| {
        bus.send(Ev::Draft(id, r == "true"));
        Ok(())
    }));
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(js), &done) };
}

/// Снимает видимую часть страницы
pub fn shot(web: &ICoreWebView2, cut: serde_json::Value, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    unsafe {
        let s = SHCreateMemStream(None).ok_or_else(windows::core::Error::empty)?;
        let from = s.clone();
        let done = CapturePreviewCompletedHandler::create(Box::new(move |r| {
            let png = r.and_then(|()| from.Seek(0, STREAM_SEEK_SET, None)).map(|()| read_uri(&from, 64 << 20));
            bus.send(Ev::Shot(png.unwrap_or_default(), cut.clone()));
            Ok(())
        }));
        web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &s, &done)
    }
}

/// Снимает страницу для стола: сжатой картинкой
pub fn card(web: &ICoreWebView2, id: u64, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    unsafe {
        let s = SHCreateMemStream(None).ok_or_else(windows::core::Error::empty)?;
        let from = s.clone();
        let done = CapturePreviewCompletedHandler::create(Box::new(move |r| {
            let data = r.and_then(|()| from.Seek(0, STREAM_SEEK_SET, None)).map(|()| read_uri(&from, 32 << 20));
            bus.send(Ev::Card(id, data.unwrap_or_default()));
            Ok(())
        }));
        web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, &s, &done)
    }
}

/// Живая карточка: пока она есть, страница присылает уменьшенные кадры, следующий — после ответа на прошлый
pub struct Live {
    pub id: u64,
    web: ICoreWebView2,
    from: ICoreWebView2DevToolsProtocolEventReceiver,
    tok: i64,
}
impl Live {
    pub fn new(web: &ICoreWebView2, id: u64, bus: &Bus) -> Result<Self> {
        let (bus, mut tok) = (bus.clone(), 0i64);
        let from = unsafe { web.GetDevToolsProtocolEventReceiver(w!("Page.screencastFrame"))? };
        unsafe {
            from.add_DevToolsProtocolEventReceived(&DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                let mut v: serde_json::Value = serde_json::from_str(&text(|p| a.ParameterObjectAsJson(p))).unwrap_or_default();
                if let (Some(n), serde_json::Value::String(data)) = (v["sessionId"].as_i64(), v["data"].take()) {
                    bus.send(Ev::Live(id, data, n));
                }
                Ok(())
            })), &mut tok)?;
        }
        crate::bubble::ask(web, "", "Page.startScreencast", &serde_json::json!({"format": "jpeg", "quality": 70, "maxWidth": 960, "maxHeight": 960, "everyNthFrame": 2}), |_| {});
        Ok(Self { id, web: web.clone(), from, tok })
    }

    pub fn seen(&self, n: i64) {
        crate::bubble::ask(&self.web, "", "Page.screencastFrameAck", &serde_json::json!({"sessionId": n}), |_| {});
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        let _ = unsafe { self.from.remove_DevToolsProtocolEventReceived(self.tok) };
        crate::bubble::ask(&self.web, "", "Page.stopScreencast", &serde_json::json!({}), |_| {});
    }
}

/// Вставляет код в поле открытой страницы, если её сайт всё ещё `host`
pub fn fill(web: &ICoreWebView2, id: u64, code: &str, host: &str, bus: &Bus) -> Result<()> {
    let function = script(include_str!("../ui/otp.js"));
    let call = format!("({})({}, {})", function.trim(), serde_json::json!(code), serde_json::json!(host));
    let (bus, host) = (bus.clone(), host.to_owned());
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, r| {
        bus.send(Ev::Filled(id, host, r == "true"));
        Ok(())
    }));
    unsafe { web.ExecuteScript(&HSTRING::from(call), &done) }
}

/// Выполняет `js` в отдельном мире страницы: сайт этого не видит и вмешаться не может
fn aside(web: &ICoreWebView2, js: String, then: impl FnOnce(serde_json::Value) + 'static) {
    use {crate::bubble::ask, serde_json::json};
    let w = web.clone();
    ask(web, "", "Page.getFrameTree", &json!({}), move |v| {
        let web = w.clone();
        ask(&w, "", "Page.createIsolatedWorld", &json!({"frameId": v["frameTree"]["frame"]["id"], "worldName": "lumi"}), move |v| {
            ask(&web, "", "Runtime.evaluate", &json!({"expression": js, "contextId": v["executionContextId"], "awaitPromise": true, "returnByValue": true}), then);
        });
    });
}

/// Ждёт, пока на странице обведут место рамкой
pub fn grab(web: &ICoreWebView2, id: u64, n: u64, color: &str, bus: &Bus) {
    let bus = bus.clone();
    let js = format!("({})({})", script(include_str!("../ui/grab.js")).trim(), serde_json::json!(color));
    aside(web, js, move |v| bus.send(Ev::Grabbed(id, n, v["result"]["value"].as_str().unwrap_or("").to_owned())));
}

pub fn ungrab(web: &ICoreWebView2) {
    aside(web, "globalThis.lumiStop?.()".into(), |_| {});
}

/// Перематывать в ролике `video` эти вставки; пустой список отменяет прежние
pub fn skip(web: &ICoreWebView2, cuts: &[crate::skip::Cut], video: &str, look: &serde_json::Value, motion: bool) {
    use serde_json::json;
    aside(web, format!("({})({}, {}, {look}, {motion})", script(include_str!("../ui/skip.js")).trim(), json!(cuts), json!(video)), |_| {});
}

/// Окно, которое открыл сайт: на первой его странице подключённых скриптов нет и сообщения оттуда не приходят.
/// Поэтому скрипт запускаем сами, а его сообщения забираем по одному. Странице всё это не видно
pub fn listen(web: &ICoreWebView2, id: u64, bus: &Bus) {
    let js = format!(
        "(() => {{ if (!window.opener) return null; const q = []; let go = null; ({})((m) => {{ m = location.host + ' ' + m; if (go) {{ go(m); go = null; }} else q.push(m); }}); return {{ next: () => new Promise((r) => {{ if (q.length) r(q.shift()); else go = r; }}) }}; }})()",
        script(include_str!("../ui/pass.js")).trim()
    );
    let (w, bus) = (web.clone(), bus.clone());
    crate::bubble::ask(web, "", "Runtime.evaluate", &serde_json::json!({"expression": js}), move |v| {
        if let Some(from) = v["result"]["objectId"].as_str() {
            next_said(w, from.to_owned(), id, bus);
        }
    });
}

/// Ждёт следующее сообщение. Когда страница сменится, ответа не будет, и цепочка закончится сама
fn next_said(web: ICoreWebView2, from: String, id: u64, bus: Bus) {
    let w = web.clone();
    let ask = serde_json::json!({"objectId": from, "functionDeclaration": "function () { return this.next(); }", "awaitPromise": true, "returnByValue": true});
    crate::bubble::ask(&web, "", "Runtime.callFunctionOn", &ask, move |v| {
        let Some((host, m)) = v["result"]["value"].as_str().filter(|m| m.len() < 8000).and_then(|m| m.split_once(" violet:login:")) else { return };
        // Пока сообщение шло, окно могло уйти на другой сайт: чужому паролю там не место
        let now = text(|p| unsafe { w.Source(p) });
        if crate::input::host(&now).eq_ignore_ascii_case(host.strip_prefix("www.").unwrap_or(host)) {
            bus.send(Ev::Login(id, now, m.to_owned()));
        }
        next_said(w, from, id, bus);
    });
}

/// Осталось ли на странице поле пароля: если да, вход не удался
pub fn login_left(web: &ICoreWebView2, id: u64, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    let js = "[...document.querySelectorAll('input[type=password]')].some((e) => { const r = e.getBoundingClientRect(); return r.width > 4 && r.height > 4 && getComputedStyle(e).visibility !== 'hidden'; })";
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, r| {
        bus.send(Ev::LoginLeft(id, r != "false"));
        Ok(())
    }));
    unsafe { web.ExecuteScript(&HSTRING::from(js), &done) }
}

/// Вписывает имя и пароль, если открыт всё ещё сайт `host`
pub fn login(web: &ICoreWebView2, user: &str, password: &str, host: &str, bus: &Bus) -> Result<()> {
    let call = format!("({})({}, {}, {})", script(include_str!("../ui/passfill.js")).trim(), serde_json::json!(user), serde_json::json!(password), serde_json::json!(host));
    let bus = bus.clone();
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, r| {
        bus.send(Ev::Logged(r.trim_matches('"').to_owned()));
        Ok(())
    }));
    unsafe { web.ExecuteScript(&HSTRING::from(call), &done) }
}

fn data_uri(s: &IStream) -> String {
    read_uri(s, 256 * 1024)
}

fn read_uri(s: &IStream, most: usize) -> String {
    let (mut data, mut buf) = (Vec::new(), [0u8; 8192]);
    loop {
        let mut n = 0u32;
        let hr = unsafe { s.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n)) };
        if hr.is_err() || n == 0 || data.len() > most {
            break;
        }
        data.extend_from_slice(&buf[..n as usize]);
    }
    if data.is_empty() { String::new() } else { format!("data:image/png;base64,{}", base64(&data)) }
}

pub fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_padding() {
        assert_eq!([base64(b"M"), base64(b"Ma"), base64(b"Man")], ["TQ==", "TWE=", "TWFu"]);
    }

    #[test]
    fn altgr_is_not_ctrl() {
        assert_eq!(shortcut(0x4B, true, false, true), None);
        assert_eq!(shortcut(0x4E, true, true, false), Some(Shortcut::Private));
        assert_eq!(shortcut(0x54, true, true, false), Some(Shortcut::ReopenTab));
        assert_eq!(shortcut(0x7B, false, false, false), Some(Shortcut::Tools(What::Open)));
        assert_eq!(shortcut(0x43, true, true, false), Some(Shortcut::Tools(What::Pick)));
    }
}
