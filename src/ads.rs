//! Блокировщик рекламы: списки правил, движок adblock-rust и связь с открытыми страницами.
//!
//! Страница ждёт ответа на каждый запрос, поэтому обработчики здесь отвечают сразу, а не через очередь событий.
//! Списки скачиваются раз в сутки в отдельном потоке; готовый движок хранится рядом с ними и при запуске читается за миг.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    hash::{BuildHasher, RandomState},
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::{Duration, Instant, SystemTime},
};

use adblock::{
    Engine,
    lists::{FilterSet, ParseOptions},
    request::Request,
    resources::{PermissionMask, Resource},
};
use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::UI::Shell::SHCreateMemStream,
    core::{HSTRING, Interface, PCWSTR, Result, w},
};

use crate::{
    crx, input,
    otp::unbase64,
    webview::{Bus, Ev, flag, script, text},
};

const PAGE_JS: &str = include_str!("../ui/ads.js");
/// Заглушки и скрипты uBlock Origin (GPL-3.0), собраны `tools/ublock.mjs`
const STUBS: &str = include_str!("../vendor/ublock.json");
/// Имя файла, адрес и можно ли списку звать скрипты с полным доступом к странице: это позволено только самому uBlock
const LISTS: [(&str, &str, bool); 8] = [
    ("easylist", "https://easylist.to/easylist/easylist.txt", false),
    ("easyprivacy", "https://easylist.to/easylist/easyprivacy.txt", false),
    ("ruadlist", "https://easylist-downloads.adblockplus.org/ruadlist.txt", false),
    ("ublock", "https://ublockorigin.github.io/uAssets/filters/filters.min.txt", true),
    ("ublock-quick", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt", true),
    ("ublock-unbreak", "https://ublockorigin.github.io/uAssets/filters/unbreak.txt", true),
    ("cookies", "https://ublockorigin.github.io/uAssets/thirdparties/easylist-cookies.txt", false),
    ("cookies-ublock", "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt", false),
];
const FRESH: Duration = Duration::from_secs(24 * 60 * 60);
/// Меняется вместе с движком и заглушками: старый готовый файл тогда собирается заново
const CACHE: &str = "engine-0.14.0-1.bin";
/// Такой же, но вместе с правилами против окон про cookies
const CACHE_CALM: &str = "engine-0.14.0-1-cookies.bin";

fn cache(cookies: bool) -> &'static str {
    if cookies { CACHE_CALM } else { CACHE }
}

/// Списки, которые сейчас нужны
fn lists(cookies: bool) -> impl Iterator<Item = &'static (&'static str, &'static str, bool)> {
    LISTS.iter().filter(move |l| cookies || !l.0.starts_with("cookies"))
}

enum Loaded {
    /// Из готового файла или собран заново
    Engine(Box<Engine>),
    /// Обновление закончилось: сколько списков не скачалось
    Done(usize),
}

struct Page {
    private: bool,
    /// Открытая страница и та, на которую переходим
    url: RefCell<String>,
    going: RefCell<String>,
    /// Растёт с каждым переходом: остановленный прежний уже не нужен
    visit: Cell<u64>,
    /// Подключённые к вкладке скрипты: сайт и ключ, пустой, пока движок не ответил
    keys: RefCell<Vec<(String, String)>>,
    blocked: Cell<u32>,
    /// Заблокированные картинки и рамки: их место нужно убрать
    gone: RefCell<Vec<String>>,
    told: Cell<bool>,
    watching: Cell<bool>,
    /// Переход остановлен ради скриптов: его запрос сервер увидеть не должен. Здесь же — откуда на страницу перешли
    stopped: Cell<bool>,
    from: RefCell<String>,
    /// Сколько скриптов ещё подключается и какие запросы страниц их ждут
    joining: Cell<u32>,
    held: RefCell<Vec<ICoreWebView2Deferral>>,
}

impl Page {
    fn has(&self, host: &str) -> bool {
        self.keys.borrow().iter().any(|k| k.0 == host)
    }

    fn joined(&self) {
        self.joining.set(self.joining.get().saturating_sub(1));
        if self.joining.get() == 0 {
            self.release();
        }
    }

    fn release(&self) {
        self.joining.set(0);
        for d in self.held.take() {
            let _ = unsafe { d.Complete() };
        }
    }
}

pub struct Ads {
    dir: PathBuf,
    engine: RefCell<Option<Engine>>,
    on: Cell<bool>,
    /// Прятать ли окна про cookies
    cookies: Cell<bool>,
    /// Их включили или выключили, пока списки были заняты: движок пора собрать заново
    again: Cell<bool>,
    /// Сайты, где реклама разрешена, и такие же только для инкогнито
    free: RefCell<[Vec<String>; 2]>,
    pages: RefCell<HashMap<u64, Rc<Page>>>,
    /// Имя, под которым страница принимает наши ответы: случайное, чтобы сайты не узнавали по нему браузер
    key: String,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
    pub busy: Cell<bool>,
    /// Последнее обновление не удалось
    pub failed: Cell<bool>,
    tried: Cell<Option<Instant>>,
}

// ---- списки

/// Условия `!#if` в списках uBlock: оставляет только то, что относится к нам
fn sift(list: &str) -> String {
    let holds = |cond: &str| {
        cond.split("||").any(|any| {
            any.split("&&").all(|one| {
                let one = one.trim();
                let (name, want) = one.strip_prefix('!').map_or((one, true), |n| (n.trim(), false));
                matches!(name, "env_chromium" | "ext_ublock" | "cap_user_stylesheet" | "true") == want
            })
        })
    };
    let (mut out, mut nest) = (String::with_capacity(list.len()), vec![]);
    for line in list.lines() {
        if let Some(cond) = line.strip_prefix("!#if") {
            nest.push(holds(cond));
        } else if line.starts_with("!#else") {
            if let Some(last) = nest.last_mut() {
                *last = !*last;
            }
        } else if line.starts_with("!#endif") {
            nest.pop();
        } else if nest.iter().all(|on| *on) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Окна про cookies мы прячем, но ни на что за человека не соглашаемся: скрипты, которые нажимают кнопки
/// или записывают ответ сайту, остаются, только если этот ответ — отказ
fn refusing(list: &str) -> String {
    const NO: [&str; 22] = [
        "0", "false", "no", "n", "off", "reject", "rejected", "deny", "denied", "decline", "declined", "disabled", "disagree", "disallow", "essential", "necessary", "required", "hide", "hidden", "close", "closed", "dismissed",
    ];
    let keep = |line: &&str| {
        let Some((_, call)) = line.split_once("+js(") else { return true };
        let args: Vec<&str> = call.trim_end_matches(')').split(',').map(str::trim).collect();
        let name = args[0].trim_end_matches(".js");
        if name.starts_with("trusted-") {
            return false;
        }
        !(name.contains("cookie") || name.contains("storage")) || args.get(2).is_some_and(|v| NO.contains(&v.trim_matches(['"', '\'']).to_lowercase().as_str()))
    };
    list.lines().filter(keep).fold(String::with_capacity(list.len()), |out, l| out + l + "\n")
}

fn file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.txt"))
}

fn equip(engine: &mut Engine) {
    engine.use_resources(serde_json::from_str::<Vec<Resource>>(STUBS).unwrap_or_default());
}

/// Собирает движок из скачанных списков; `None`, если списков ещё нет
fn build(dir: &Path, cookies: bool) -> Option<Engine> {
    let mut set = FilterSet::new(false);
    let mut any = false;
    for &(name, _, trusted) in lists(cookies) {
        let Ok(list) = std::fs::read_to_string(file(dir, name)) else { continue };
        let permissions = PermissionMask::from_bits(u8::from(trusted));
        let list = if name.starts_with("cookies") { refusing(&sift(&list)) } else { sift(&list) };
        set.add_filter_list(list, ParseOptions { permissions, ..ParseOptions::default() });
        any = true;
    }
    let mut engine = any.then(|| Engine::new_with_filter_set(set))?;
    if std::fs::write(dir.join(cache(cookies)), engine.serialize()).is_ok() {
        let _ = std::fs::remove_file(dir.join(cache(!cookies)));
    }
    equip(&mut engine);
    Some(engine)
}

fn cached(dir: &Path, cookies: bool) -> Option<Engine> {
    let data = std::fs::read(dir.join(cache(cookies))).ok()?;
    let mut engine = Engine::default();
    engine.deserialize(&data).ok()?;
    equip(&mut engine);
    Some(engine)
}

fn age(path: &Path) -> Option<Duration> {
    SystemTime::now().duration_since(std::fs::metadata(path).ok()?.modified().ok()?).ok()
}

/// Скачивает устаревшие списки; `true` в ответе — что-то изменилось, число — сколько не скачалось
fn refresh(dir: &Path, all: bool, cookies: bool) -> (bool, usize) {
    let _ = std::fs::create_dir_all(dir);
    let stale = lists(cookies).filter(|(name, ..)| all || age(&file(dir, name)).is_none_or(|a| a > FRESH));
    let work: Vec<_> = stale.map(|&(name, url, _)| {
        let to = file(dir, name);
        std::thread::spawn(move || {
            // Вместо списка могла прийти страница с ошибкой или обрывок
            let Some(list) = crx::plain(url).filter(|l| l.len() > 1000 && !l.trim_start().starts_with('<')) else { return false };
            let part = to.with_extension("part");
            std::fs::write(&part, list).and_then(|()| std::fs::rename(&part, &to)).is_ok()
        })
    }).collect();
    let done: Vec<bool> = work.into_iter().map(|t| t.join().unwrap_or(false)).collect();
    (done.contains(&true), done.iter().filter(|ok| !**ok).count())
}

// ---- состояние

impl Ads {
    pub fn new(dir: PathBuf, bus: &Bus, on: bool, cookies: bool, free: Vec<String>, net: bool) -> Rc<Self> {
        let (tx, rx) = channel();
        let ads = Rc::new(Self {
            dir,
            engine: RefCell::default(),
            on: Cell::new(on),
            cookies: Cell::new(cookies),
            again: Cell::new(false),
            free: RefCell::new([free, vec![]]),
            pages: RefCell::default(),
            key: format!("{:x}", RandomState::new().hash_one(0)),
            tx,
            rx,
            busy: Cell::new(false),
            failed: Cell::new(false),
            tried: Cell::new(None),
        });
        if on {
            ads.load(bus, net);
        }
        ads
    }

    /// Читает готовый движок и, если пора, обновляет списки
    fn load(&self, bus: &Bus, net: bool) {
        self.busy.set(true);
        self.tried.set(Some(Instant::now()));
        let (dir, tx, wake, cookies) = (self.dir.clone(), self.tx.clone(), bus.waker(), self.cookies.get());
        std::thread::spawn(move || {
            let say = |m| {
                let _ = tx.send(m);
                let _ = wake.send_event(());
            };
            // Готовый, но собранный без окон про cookies или с ними, выручит, пока собирается нужный
            let other = if let Some(e) = cached(&dir, cookies) {
                say(Loaded::Engine(Box::new(e)));
                false
            } else {
                if let Some(e) = cached(&dir, !cookies) {
                    say(Loaded::Engine(Box::new(e)));
                }
                true
            };
            if other && let Some(e) = build(&dir, cookies) {
                say(Loaded::Engine(Box::new(e)));
            }
            let (new, lost) = if net { refresh(&dir, false, cookies) } else { (false, 0) };
            if new && let Some(e) = build(&dir, cookies) {
                say(Loaded::Engine(Box::new(e)));
            }
            say(Loaded::Done(lost));
        });
    }

    /// Обновляет списки; `all` — все, даже свежие
    pub fn update(&self, bus: &Bus, all: bool) {
        if !self.on.get() || self.busy.replace(true) {
            return;
        }
        self.tried.set(Some(Instant::now()));
        let (dir, tx, wake, cookies) = (self.dir.clone(), self.tx.clone(), bus.waker(), self.cookies.get());
        std::thread::spawn(move || {
            let (new, lost) = refresh(&dir, all, cookies);
            if new && let Some(e) = build(&dir, cookies) {
                let _ = tx.send(Loaded::Engine(Box::new(e)));
            }
            let _ = tx.send(Loaded::Done(lost));
            let _ = wake.send_event(());
        });
    }

    /// Пора ли обновлять: браузер может работать неделями. Без сети пробуем не чаще раза в час
    pub fn stale(&self) -> bool {
        self.on.get() && !self.busy.get() && self.tried.get().is_none_or(|t| t.elapsed() > Duration::from_secs(3600)) && self.updated().is_none_or(|a| a > FRESH)
    }

    /// Когда обновлялся самый старый список
    pub fn updated(&self) -> Option<Duration> {
        lists(self.cookies.get()).map(|(name, ..)| age(&file(&self.dir, name))).try_fold(Duration::ZERO, |max, a| a.map(|a| max.max(a)))
    }

    fn take(&self, m: Loaded) {
        match m {
            // Пока движок собирался, блокировщик могли выключить
            Loaded::Engine(e) => *self.engine.borrow_mut() = self.on.get().then_some(*e),
            Loaded::Done(lost) => {
                self.busy.set(false);
                self.failed.set(lost > 0);
            }
        }
    }

    /// Забирает готовое из фонового потока; `true`, если что-то изменилось
    pub fn poll(&self) -> bool {
        let mut any = false;
        while let Ok(m) = self.rx.try_recv() {
            self.take(m);
            any = true;
        }
        any
    }

    /// Перед первой страницей ждём готовый движок, иначе реклама на ней успеет загрузиться. Обычно это миг
    pub fn wait(&self) {
        while self.on.get() && self.busy.get() && self.engine.borrow().is_none() && [false, true].iter().any(|c| self.dir.join(cache(*c)).exists()) {
            match self.rx.recv_timeout(Duration::from_millis(1500)) {
                Ok(m) => self.take(m),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    pub fn ready(&self) -> bool {
        self.engine.borrow().is_some()
    }

    pub fn turn(&self, on: bool, bus: &Bus, net: bool) {
        if self.on.replace(on) == on {
            return;
        }
        if on && !self.ready() {
            self.load(bus, net);
        } else if !on {
            // Движок занимает десятки мегабайт
            *self.engine.borrow_mut() = None;
        }
    }

    /// Включает или выключает правила против окон про cookies; прежний движок работает, пока не готов новый
    pub fn calm(&self, on: bool, bus: &Bus, net: bool) {
        if self.cookies.replace(on) != on && self.on.get() {
            if self.busy.get() { self.again.set(true) } else { self.load(bus, net) }
        }
    }

    /// Пора ли собрать движок заново: выбор поменяли, пока шла прошлая сборка
    pub fn redo(&self, bus: &Bus, net: bool) {
        if self.on.get() && !self.busy.get() && self.again.take() {
            self.load(bus, net);
        }
    }

    pub fn free(&self) -> Vec<String> {
        self.free.borrow()[0].clone()
    }

    /// Разрешает рекламу на сайте или снова блокирует. Разрешённое в инкогнито на диск не попадает
    pub fn allow(&self, host: &str, on: bool, private: bool) {
        let [open, hidden] = &mut *self.free.borrow_mut();
        open.retain(|h| (private && on) || h != host);
        hidden.retain(|h| h != host);
        if on {
            if private { hidden } else { open }.push(host.into());
        }
    }

    pub fn allowed(&self, url: &str, private: bool) -> bool {
        let host = input::host(url);
        let free = self.free.borrow();
        free[0].iter().any(|h| h == host) || (private && free[1].iter().any(|h| h == host))
    }

    pub fn blocked(&self, id: u64) -> u32 {
        self.pages.borrow().get(&id).map_or(0, |p| p.blocked.get())
    }

    fn acts(&self, p: &Page, url: &str) -> bool {
        self.on.get() && self.ready() && url.starts_with("http") && !self.allowed(url, p.private)
    }

    // ---- страницы

    /// Подключает блокировщик к вкладке. Вызывать до первого перехода
    pub fn attach(self: &Rc<Self>, env: &ICoreWebView2Environment, web: &ICoreWebView2, id: u64, private: bool, bus: &Bus) -> Result<()> {
        let page = Rc::new(Page {
            private,
            url: RefCell::default(),
            going: RefCell::default(),
            visit: Cell::new(0),
            keys: RefCell::default(),
            blocked: Cell::new(0),
            gone: RefCell::default(),
            told: Cell::new(false),
            watching: Cell::new(false),
            stopped: Cell::new(false),
            from: RefCell::default(),
            joining: Cell::new(0),
            held: RefCell::default(),
        });
        self.pages.borrow_mut().insert(id, page.clone());
        let mut tok = 0i64;
        unsafe {
            let (ads, p) = (self.clone(), page.clone());
            web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |w, a| {
                let (Some(w), Some(a)) = (w, a) else { return Ok(()) };
                ads.enter(&w, &p, &a)
            })), &mut tok)?;
            let (ads, p) = (self.clone(), page.clone());
            web.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |w, a| {
                if let (Some(w), Some(a)) = (w, a) {
                    ads.enter_frame(&w, &p, &text(|s| a.Uri(s)));
                }
                Ok(())
            })), &mut tok)?;
            let (ads, p) = (self.clone(), page.clone());
            web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    ads.dress(&w, &p);
                }
                Ok(())
            })), &mut tok)?;
            let (ads, p) = (self.clone(), page.clone());
            web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |w, a| {
                let (Some(w), Some(a)) = (w, a) else { return Ok(()) };
                let m = text(|s| a.TryGetWebMessageAsString(s));
                // Сообщение может прислать и сам сайт, но узнает он лишь правила из открытых списков
                if let Some(names) = m.strip_prefix("violet:ads:").filter(|n| n.len() < 1 << 20)
                    && ads.acts(&p, &p.url.borrow())
                    && let Ok([classes, ids]) = serde_json::from_str::<[Vec<String>; 2]>(names)
                    && let Some(e) = &*ads.engine.borrow()
                {
                    let css = e.hidden_class_id_selectors(classes, ids, &HashSet::from_iter(ads.spared(e, &p)));
                    if !css.is_empty() {
                        ads.tell(&w, &json!({"css": css}));
                    }
                }
                Ok(())
            })), &mut tok)?;
            let (ads, p, env, bus) = (self.clone(), page.clone(), env.clone(), bus.clone());
            web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, a| {
                a.map_or(Ok(()), |a| ads.judge(&env, &p, id, &a, &bus))
            })), &mut tok)?;
        }
        self.watch(web, &page)
    }

    pub fn forget(&self, id: u64) {
        self.pages.borrow_mut().remove(&id);
    }

    /// Запросы проходят через нас, только пока блокировщик включён: выключенный не стоит ничего
    fn watch(&self, web: &ICoreWebView2, p: &Page) -> Result<()> {
        let on = self.on.get();
        if p.watching.replace(on) == on {
            return Ok(());
        }
        let (all, kind, from) = (w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL);
        unsafe {
            match web.cast::<ICoreWebView2_22>() {
                Ok(w) if on => w.AddWebResourceRequestedFilterWithRequestSourceKinds(all, kind, from),
                Ok(w) => w.RemoveWebResourceRequestedFilterWithRequestSourceKinds(all, kind, from),
                Err(_) if on => web.AddWebResourceRequestedFilter(all, kind),
                Err(_) => web.RemoveWebResourceRequestedFilter(all, kind),
            }
        }
    }

    pub fn rewatch(&self, web: &ICoreWebView2, id: u64) {
        if let Some(p) = self.pages.borrow().get(&id) {
            let _ = self.watch(web, p);
        }
    }

    fn tell(&self, web: &ICoreWebView2, what: &Value) {
        let js = format!("window[Symbol.for({})]?.({what})", json!(self.key));
        let _ = unsafe { web.ExecuteScript(&HSTRING::from(js), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())))) };
    }

    /// Правила, от которых сайт освобождён в самих списках
    fn spared(&self, e: &Engine, p: &Page) -> HashSet<String> {
        e.url_cosmetic_resources(&p.url.borrow()).exceptions
    }

    /// Начался переход. Скрипты против рекламы должны стоять раньше самой страницы, а движок принимает их только между переходами.
    /// Поэтому, если сайту они нужны, а в этой вкладке их ещё нет, останавливаем переход, подключаем их и сразу переходим снова
    fn enter(&self, web: &ICoreWebView2, p: &Rc<Page>, a: &ICoreWebView2NavigationStartingEventArgs) -> Result<()> {
        let url = text(|s| unsafe { a.Uri(s) });
        p.visit.set(p.visit.get() + 1);
        p.release();
        p.gone.borrow_mut().clear();
        p.blocked.set(0);
        p.told.set(false);
        *p.going.borrow_mut() = url.clone();
        p.stopped.set(false);
        if !self.acts(p, &url) || p.has(host(&url)) {
            return Ok(());
        }
        let calls = self.engine.borrow().as_ref().map_or(String::new(), |e| calls(e, &url));
        if calls.is_empty() {
            return Ok(());
        }
        unsafe {
            let mut kind = COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT;
            if let Ok(a) = a.cast::<ICoreWebView2NavigationStartingEventArgs3>() {
                a.NavigationKind(&mut kind)?;
            }
            let head = a.RequestHeaders()?;
            // Отправленную форму повторять нельзя, а «Назад» сбило бы историю
            if kind == COREWEBVIEW2_NAVIGATION_KIND_BACK_OR_FORWARD || flag(|b| head.Contains(w!("Content-Type"), b)) {
                return self.join(web, p, host(&url), &calls, || {});
            }
            *p.from.borrow_mut() = if flag(|b| head.Contains(w!("Referer"), b)) { text(|s| head.GetHeader(w!("Referer"), s)) } else { String::new() };
            p.stopped.set(true);
            a.SetCancel(true)?;
            let (page, w, visit, to) = (p.clone(), web.clone(), p.visit.get(), url.clone());
            let again = move || {
                if page.visit.get() != visit {
                    return;
                }
                page.stopped.set(false);
                let from = page.from.take();
                // Обычный переход не даёт указать, с какой страницы пришли, а этот даёт
                let ask = json!({"url": to, "referrer": from, "referrerPolicy": "unsafeUrl", "transitionType": "link"}).to_string();
                let sent = !from.is_empty() && w.CallDevToolsProtocolMethod(w!("Page.navigate"), &HSTRING::from(ask), &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())))).is_ok();
                if !sent {
                    let _ = w.Navigate(&HSTRING::from(&to));
                }
            };
            self.join(web, p, host(&url), &calls, again)
        }
    }

    /// Страница открылась: прячем на ней рекламу
    fn dress(&self, web: &ICoreWebView2, p: &Page) {
        let url = text(|s| unsafe { web.Source(s) });
        *p.url.borrow_mut() = url.clone();
        if !self.acts(p, &url) {
            return;
        }
        if let Some(e) = &*self.engine.borrow() {
            let js = HSTRING::from(self.look(e, &url));
            let _ = unsafe { web.ExecuteScript(&js, &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())))) };
        }
    }

    fn enter_frame(&self, web: &ICoreWebView2, p: &Rc<Page>, url: &str) {
        let top = p.url.borrow().clone();
        if !self.acts(p, &top) || !url.starts_with("http") || host(url) == host(&top) || p.has(host(url)) {
            return;
        }
        let js = self.engine.borrow().as_ref().map_or(String::new(), |e| {
            let found = e.url_cosmetic_resources(url);
            let hide = if found.hide_selectors.is_empty() && found.procedural_actions.is_empty() { String::new() } else { self.look(e, url) };
            hide + &calls(e, url)
        });
        if !js.is_empty() {
            // Запрос самой рамки подождёт скрипт в `judge`
            p.joining.set(p.joining.get() + 1);
            // Ответ для рамки прежней страницы новую не касается
            let (page, visit) = (p.clone(), p.visit.get());
            let ready = move || if page.visit.get() == visit { page.joined() };
            if self.join(web, p, host(url), &js, ready).is_err() {
                p.joined();
            }
        }
    }

    /// Скрипт, который прячет рекламу на странице с этим адресом
    fn look(&self, engine: &Engine, url: &str) -> String {
        let found = engine.url_cosmetic_resources(url);
        let cfg = json!({"host": host(url), "key": self.key, "hide": found.hide_selectors, "acts": found.procedural_actions, "generic": !found.generichide});
        format!("({})({cfg});\n", script(PAGE_JS).trim())
    }

    /// Подключает к вкладке скрипт для этого сайта; `then` выполняется, когда он на месте
    fn join(&self, web: &ICoreWebView2, p: &Rc<Page>, host: &str, js: &str, then: impl FnOnce() + 'static) -> Result<()> {
        // Помним несколько последних сайтов: возврат на них обходится без остановки
        if p.keys.borrow().len() >= 12 {
            let (_, key) = p.keys.borrow_mut().remove(0);
            drop_script(web, &key);
        }
        p.keys.borrow_mut().push((host.into(), String::new()));
        let (page, w, host) = (p.clone(), web.clone(), host.to_owned());
        let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, key| {
            match page.keys.borrow_mut().iter_mut().find(|k| k.0 == host && k.1.is_empty()) {
                Some(k) => k.1 = key,
                // Пока подключали, сайту разрешили рекламу
                None => drop_script(&w, &key),
            }
            then();
            Ok(())
        }));
        unsafe { web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &done) }
    }

    /// Отключает от вкладки все скрипты: изменились правила или исключения
    pub fn reset(&self, web: &ICoreWebView2, id: u64) {
        let Some(p) = self.pages.borrow().get(&id).cloned() else { return };
        for (_, key) in p.keys.take() {
            drop_script(web, &key);
        }
    }

    /// Пропустить запрос, отклонить или подменить заглушкой
    fn judge(&self, env: &ICoreWebView2Environment, p: &Page, id: u64, a: &ICoreWebView2WebResourceRequestedEventArgs, bus: &Bus) -> Result<()> {
        let engine = self.engine.borrow();
        let Some(engine) = engine.as_ref().filter(|_| self.on.get()) else { return Ok(()) };
        unsafe {
            let ask = a.Request()?;
            let url = text(|s| ask.Uri(s));
            let mut kind = Default::default();
            a.ResourceContext(&mut kind)?;
            let main = kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && url == *p.going.borrow();
            if kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && !main && p.joining.get() > 0 {
                p.held.borrow_mut().push(a.GetDeferral()?);
            }
            let top = p.url.borrow();
            if main && p.stopped.get() {
                let head = ask.Headers()?;
                if flag(|b| head.Contains(w!("Referer"), b)) {
                    *p.from.borrow_mut() = text(|s| head.GetHeader(w!("Referer"), s));
                }
                return a.SetResponse(&env.CreateWebResourceResponse(None, 204, w!("No Content"), PCWSTR::null())?);
            }
            if main || !url.starts_with("http") || !self.acts(p, &top) {
                return Ok(());
            }
            let head = ask.Headers()?;
            let get = |name: PCWSTR| if flag(|b| head.Contains(name, b)) { text(|s| head.GetHeader(name, s)) } else { String::new() };
            let from = get(w!("Referer"));
            let from = if from.starts_with("http") { &from } else { &*top };
            let Ok(request) = Request::new(&url, from, name(kind), &text(|s| ask.Method(s))) else { return Ok(()) };
            let found = engine.check_network_request(&request);
            if !found.should_block() {
                return Ok(());
            }
            p.blocked.set(p.blocked.get() + 1);
            if let Some((mime, body)) = found.redirect.as_deref().and_then(stub) {
                let origin = get(w!("Origin"));
                let allow = if origin.is_empty() { "*".into() } else { format!("{origin}\r\nAccess-Control-Allow-Credentials: true") };
                let stream = SHCreateMemStream(Some(&body));
                a.SetResponse(&env.CreateWebResourceResponse(stream.as_ref(), 200, w!("OK"), &HSTRING::from(format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: {allow}")))?)?;
            } else {
                let frame = kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
                if (frame || kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE) && p.gone.borrow().len() < 2000 {
                    p.gone.borrow_mut().push(url);
                }
                // Пустой ответ рамке движок заменил бы своей страницей с ошибкой
                let stream = frame.then(|| SHCreateMemStream(Some(b"<!doctype html>"))).flatten();
                a.SetResponse(&env.CreateWebResourceResponse(stream.as_ref(), 403, w!("Blocked"), if frame { w!("Content-Type: text/html") } else { PCWSTR::null() })?)?;
            }
            if !p.told.replace(true) {
                bus.send(Ev::Blocked(id));
            }
            Ok(())
        }
    }

    /// Убирает с открытой страницы места от заблокированного; отвечает, сколько всего заблокировано
    pub fn tidy(&self, web: Option<&ICoreWebView2>, id: u64) -> u32 {
        let Some(p) = self.pages.borrow().get(&id).cloned() else { return 0 };
        p.told.set(false);
        let gone = p.gone.take();
        if let Some(web) = web.filter(|_| !gone.is_empty()) {
            self.tell(web, &json!({"gone": gone}));
        }
        p.blocked.get()
    }

    /// Рекламное ли это окно
    pub fn popup(&self, id: u64, url: &str) -> bool {
        let Some(p) = self.pages.borrow().get(&id).cloned() else { return false };
        let top = p.url.borrow();
        self.acts(&p, &top)
            && url.starts_with("http")
            && self.engine.borrow().as_ref().is_some_and(|e| Request::new(url, &top, "popup", "get").is_ok_and(|r| e.check_network_request(&r).should_block()))
    }
}

/// Скрипты против рекламы, которые нужны странице с этим адресом
fn calls(engine: &Engine, url: &str) -> String {
    let js = engine.url_cosmetic_resources(url).injected_script;
    if js.is_empty() { js } else { format!("(function () {{ if (location.hostname !== {}) return; const scriptletGlobals = {{}};\n{js}\n}})();", json!(host(url))) }
}

fn drop_script(web: &ICoreWebView2, key: &str) {
    if !key.is_empty() {
        let _ = unsafe { web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(key)) };
    }
}

/// Один ли это сайт: поддомены считаются им же
pub fn same_site(a: &str, b: &str) -> bool {
    let (x, y) = (host(a), host(b));
    // У цифровых адресов поддоменов нет
    let number = |h: &str| h.starts_with('[') || h.parse::<std::net::IpAddr>().is_ok();
    x == y || (!number(x) && !number(y) && Request::new(a, b, "document", "get").is_ok_and(|r| !r.is_third_party))
}

/// Куда сайты открывают окна по делу: вход, оплата, «поделиться»
pub fn welcome(url: &str) -> bool {
    const KNOWN: [&str; 32] = [
        "google.com", "youtube.com", "apple.com", "microsoft.com", "microsoftonline.com", "live.com", "facebook.com", "instagram.com", "whatsapp.com", "x.com", "twitter.com", "t.me", "telegram.org", "telegram.me",
        "github.com", "gitlab.com", "discord.com", "linkedin.com", "reddit.com", "pinterest.com", "tiktok.com", "twitch.tv", "spotify.com", "steampowered.com", "steamcommunity.com", "paypal.com", "stripe.com", "amazon.com",
        "viber.com", "wikipedia.org", "liqpay.ua", "monobank.ua",
    ];
    let host = host(url);
    let query = url.split_once('?').map_or("", |q| q.1);
    (url.starts_with("https:") && KNOWN.iter().any(|k| host.strip_suffix(k).is_some_and(|h| h.is_empty() || h.ends_with('.'))))
        || (query.contains("client_id=") && (query.contains("redirect_uri=") || query.contains("response_type="))) || query.contains("SAMLRequest=")
}

/// Имя сайта целиком, как его видит сама страница
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let place = rest.split(['/', '?', '#']).next().unwrap_or("");
    let place = place.rsplit('@').next().unwrap_or("");
    if place.starts_with('[') { place.split_inclusive(']').next().unwrap_or("") } else { place.split(':').next().unwrap_or("") }
}

fn name(kind: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match kind {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
        _ => "other",
    }
}

/// Заглушка вида `data:вид;base64,…`
fn stub(data: &str) -> Option<(&str, Vec<u8>)> {
    let (mime, body) = data.strip_prefix("data:")?.split_once(";base64,")?;
    Some((mime, unbase64(body)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(list: &str) -> Engine {
        let mut set = FilterSet::new(false);
        set.add_filter_list(sift(list), ParseOptions { permissions: PermissionMask::from_bits(1), ..ParseOptions::default() });
        let mut e = Engine::new_with_filter_set(set);
        equip(&mut e);
        e
    }

    #[test]
    fn conditions_pick_our_part() {
        let list = "a\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if !env_mobile && env_chromium\nd\n!#if cap_html_filtering\ne\n!#endif\nf\n!#endif\ng";
        assert_eq!(sift(list).split_whitespace().collect::<String>(), "acdfg");
    }

    #[test]
    fn knows_sites() {
        assert!(same_site("https://a.example.co.uk/x", "https://b.example.co.uk/"));
        assert!(!same_site("https://ads.net/x", "https://example.com/"));
        assert!(!same_site("http://localhost:1/", "http://127.0.0.1:1/") && !same_site("http://127.0.0.1:1/", "http://localhost:1/") && !same_site("http://10.0.0.1/", "http://10.0.0.2/"));
        assert!(welcome("https://accounts.google.com/o/oauth2/auth?x=1") && welcome("https://id.site.net/go?client_id=1&redirect_uri=x"));
        assert!(!welcome("https://notgoogle.com/") && !welcome("http://google.com/") && !welcome("https://ads.net/?u=google.com"));
    }

    #[test]
    fn blocks_replaces_and_injects() {
        let e = engine("||ads.example^\n@@||ads.example/ok.js\n||count.example/a.js$script,redirect=noop.js\nnews.example##.promo\nnews.example##+js(set, adsOn, false)\nnews.example##+js(trusted-set, x, 1)\nnews.example##+js(json-prune, ads)\n||pop.example^$popup");
        let ask = |url: &str, kind: &str| e.check_network_request(&Request::new(url, "https://news.example/", kind, "get").unwrap());
        assert!(ask("https://ads.example/a.js", "script").should_block());
        assert!(!ask("https://ads.example/ok.js", "script").should_block());
        assert!(!ask("https://news.example/a.js", "script").should_block());
        assert!(ask("https://pop.example/", "popup").should_block() && !ask("https://pop.example/", "image").should_block());
        let found = ask("https://count.example/a.js", "script");
        let (mime, body) = found.redirect.as_deref().and_then(stub).unwrap();
        assert!(mime == "application/javascript" && !body.is_empty());
        let page = e.url_cosmetic_resources("https://news.example/x");
        assert!(page.hide_selectors.contains(".promo"));
        for part in ["function setConstant", "function trustedSetConstant", "function jsonPrune", "function safeSelf"] {
            assert!(page.injected_script.contains(part), "{part}");
        }
    }

    #[test]
    fn cookies_are_never_accepted() {
        let list = "##.cookie-bar\na.example##+js(set-cookie, consent, reject)\nb.example##+js(set-cookie, consent, accept)\nc.example##+js(trusted-click-element, .accept)\nd.example##+js(set-local-storage-item, ok, true)\ne.example##+js(set, popup, false)\nf.example##+js(set-cookie, seen)\n";
        let kept: String = refusing(list).lines().map(|l| &l[..1]).collect();
        assert_eq!(kept, "#ae");
    }

    #[test]
    fn hosts() {
        assert_eq!([host("https://www.a.com:81/x?u=b@c"), host("http://me@a.com"), host("https://[::1]:8/")], ["www.a.com", "a.com", "[::1]"]);
    }
}
