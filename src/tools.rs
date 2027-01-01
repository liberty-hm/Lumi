//! Инструменты разработчика внутри окна. Движок умеет открывать их только отдельным окном, поэтому мы сами открываем их страницу
//! под сайтом и передаём сообщения между ней и вкладкой. Порт отладки не нужен: всё идёт внутри программы.
use std::{cell::{Cell, RefCell}, rc::Rc};

use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::Foundation::HWND,
    core::{HSTRING, Interface, PCWSTR, Result, w},
};

use crate::{
    bubble::ask,
    webview::{Bus, Ev, create, down_ctrl, flag, script, text, tool_keys},
};

pub enum Say {
    Made(Result<ICoreWebView2Controller>),
    /// Место, оставленное под сайт: x, y, ширина, высота
    Place([f64; 4]),
    /// Нарисованы, можно показывать
    Ready,
    Close,
}

/// Что сделать, когда инструменты открыты
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Open,
    /// Выбрать элемент на странице мышью
    Pick,
    Console,
    /// Показать код элемента в этой точке страницы
    At(f64, f64),
}

const JS: &str = include_str!("../ui/tools.js");
/// События протокола отладки: подписаться сразу на все движок не даёт, только поимённо
const EVENTS: &str = include_str!("tools_events.txt");
const HOME: &str = "devtools://devtools/";

/// Связь между страницей инструментов и сайтом
pub struct Link {
    page: ICoreWebView2,
    front: ICoreWebView2,
    /// Отдельное подключение к сайту: когда оно рвётся, движок сам отменяет всё, что инструменты включили
    session: RefCell<String>,
    /// Сообщения, пришедшие раньше, чем подключились
    held: RefCell<Vec<Value>>,
    events: RefCell<Vec<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>>,
    /// Ждут отправки инструментам: большой сайт присылает тысячи мелких сообщений, и по одному они заняли бы секунды
    queue: RefCell<Vec<String>>,
    busy: Cell<bool>,
}

/// Сколько букв уходит инструментам за раз
const BATCH: usize = 1 << 20;

impl Link {
    pub fn new(page: &ICoreWebView2, front: &ICoreWebView2) -> Rc<Self> {
        let link = Rc::new(Self { page: page.clone(), front: front.clone(), session: Default::default(), held: Default::default(), events: Default::default(), queue: Default::default(), busy: Cell::new(false) });
        for name in EVENTS.lines() {
            let _ = link.listen(name);
        }
        link
    }

    fn listen(self: &Rc<Self>, name: &'static str) -> Result<()> {
        let link = Rc::downgrade(self);
        let mut tok = 0i64;
        unsafe {
            let from = self.page.GetDevToolsProtocolEventReceiver(&HSTRING::from(name))?;
            from.add_DevToolsProtocolEventReceived(
                &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, a| {
                    let (Some(link), Some(a)) = (link.upgrade(), a) else { return Ok(()) };
                    let session = a.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>().map_or(String::new(), |a| text(|p| a.SessionId(p)));
                    // Без номера — подключение самого браузера, инструментов оно не касается
                    if session.is_empty() {
                        return Ok(());
                    }
                    let params: Value = serde_json::from_str(&text(|p| a.ParameterObjectAsJson(p))).unwrap_or_default();
                    link.tell(json!({"method": name, "params": params}), &session);
                    Ok(())
                })),
                &mut tok,
            )?;
            self.events.borrow_mut().push((from, tok));
        }
        Ok(())
    }

    /// Подключается к сайту заново: страница инструментов открылась или перезагрузилась
    pub fn start(self: &Rc<Self>) {
        self.detach();
        self.held.borrow_mut().clear();
        let link = self.clone();
        ask(&self.page, "", "Target.getTargetInfo", &json!({}), move |v| {
            let l = link.clone();
            ask(&link.page, "", "Target.attachToTarget", &json!({"targetId": v["targetInfo"]["targetId"], "flatten": true}), move |v| {
                l.session.replace(v["sessionId"].as_str().unwrap_or("").to_owned());
                for m in l.held.take() {
                    l.pass(m);
                }
            });
        });
    }

    fn detach(&self) {
        let old = self.session.take();
        if !old.is_empty() {
            ask(&self.page, "", "Target.detachFromTarget", &json!({"sessionId": old}), |_| {});
        }
    }

    pub fn stop(&self) {
        self.detach();
        for (from, tok) in self.events.take() {
            let _ = unsafe { from.remove_DevToolsProtocolEventReceived(tok) };
        }
    }

    /// Команда от инструментов сайту
    pub fn pass(self: &Rc<Self>, m: Value) {
        let own = self.session.borrow().clone();
        if own.is_empty() {
            self.held.borrow_mut().push(m);
            return;
        }
        let session = m["sessionId"].as_str().unwrap_or(&own).to_owned();
        let (link, id, to) = (self.clone(), m["id"].clone(), session.clone());
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, answer| {
            let v = serde_json::from_str::<Value>(&answer);
            let reply = match r {
                Ok(()) => json!({"id": id, "result": v.unwrap_or(json!({}))}),
                Err(e) => json!({"id": id, "error": v.ok().filter(|v| v["message"].is_string()).unwrap_or_else(|| json!({"code": -32000, "message": e.message()}))}),
            };
            link.tell(reply, &to);
            Ok(())
        }));
        let (method, params) = (HSTRING::from(m["method"].as_str().unwrap_or("")), HSTRING::from(m.get("params").map_or("{}".into(), Value::to_string)));
        let sent = unsafe { self.page.cast::<ICoreWebView2_11>().and_then(|w| w.CallDevToolsProtocolMethodForSession(&HSTRING::from(&session), &method, &params, &done)) };
        if let Err(e) = sent {
            self.tell(json!({"id": m["id"], "error": {"code": -32000, "message": e.message()}}), &session);
        }
    }

    fn tell(self: &Rc<Self>, mut m: Value, session: &str) {
        if session != *self.session.borrow() {
            m["sessionId"] = session.into();
        }
        self.queue.borrow_mut().push(json!(m.to_string()).to_string());
        self.flush();
    }

    /// Первое сообщение уходит сразу, а накопившиеся за время его доставки — следующей пачкой
    fn flush(self: &Rc<Self>) {
        if self.busy.get() || self.queue.borrow().is_empty() {
            return;
        }
        let pack = {
            let mut queue = self.queue.borrow_mut();
            let mut size = 0;
            let n = queue.iter().take_while(|m| { let fits = size < BATCH; size += m.len(); fits }).count();
            queue.drain(..n).collect::<Vec<_>>().join(",")
        };
        self.busy.set(true);
        let link = Rc::downgrade(self);
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, _| {
            if let Some(link) = link.upgrade() {
                link.busy.set(false);
                link.flush();
            }
            Ok(())
        }));
        if unsafe { self.front.ExecuteScript(&HSTRING::from(format!("violetIn([{pack}])")), &done) }.is_err() {
            self.busy.set(false);
        }
    }

    /// Выделяет в дереве элемент, который стоит в этой точке страницы
    fn reveal(self: &Rc<Self>, x: f64, y: f64) {
        let (link, session) = (self.clone(), self.session.borrow().clone());
        ask(&self.page, &session.clone(), "Page.getLayoutMetrics", &json!({}), move |v| {
            // Поиск идёт от начала документа, а не от края окна
            let shift = |k: &str| v["cssVisualViewport"][k].as_f64().unwrap_or(0.0);
            let at = json!({"x": (x + shift("pageX")) as i64, "y": (y + shift("pageY")) as i64});
            let l = link.clone();
            ask(&link.page, &session.clone(), "DOM.getNodeForLocation", &at, move |v| {
                if v["backendNodeId"].is_number() {
                    l.tell(json!({"method": "Overlay.inspectNodeRequested", "params": {"backendNodeId": v["backendNodeId"]}}), &session);
                }
            });
        });
    }

    pub fn act(self: &Rc<Self>, what: What) {
        match what {
            What::Open => {}
            What::Pick => run(&self.front, "violetDo('pick')"),
            What::Console => run(&self.front, "violetDo('console')"),
            What::At(x, y) => self.reveal(x, y),
        }
    }

    pub fn look(&self, look: &Value) {
        run(&self.front, &format!("violetLook({look})"));
    }
}

fn run(web: &ICoreWebView2, js: &str) {
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(js), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())))) };
}

/// `n` — номер панели: сообщения от уже закрытых отбрасываются
pub fn create_tools(env: &ICoreWebView2Environment, host: HWND, private: bool, n: u64, bus: &Bus) -> Result<()> {
    let (bus, env2) = (bus.clone(), env.clone());
    create(env, host, private, move |c| {
        let c = c.and_then(|c| setup(&env2, &c, private, &bus).map(|()| c));
        bus.send(Ev::Tools(n, Say::Made(c)));
    })
}

fn setup(env: &ICoreWebView2Environment, c: &ICoreWebView2Controller, private: bool, bus: &Bus) -> Result<()> {
    let mut tok = 0i64;
    unsafe {
        tool_keys(c, bus)?;
        let w = c.CoreWebView2()?;
        crate::down::watch(&w, 0, private, bus)?;
        let s = w.Settings()?;
        s.SetAreDevToolsEnabled(false)?;
        s.SetAreDefaultContextMenusEnabled(false)?;
        s.SetIsStatusBarEnabled(false)?;
        // Ctrl+F, Ctrl+P и прочие клавиши у инструментов свои
        s.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;
        w.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                let to = text(|p| a.Uri(p));
                a.SetCancel(!to.starts_with(HOME) && to != "about:blank")
            })),
            &mut tok,
        )?;
        // В сеть страница инструментов сама не ходит: ни за новостями Edge, ни за рекламой
        for all in ["http://*", "https://*"] {
            w.AddWebResourceRequestedFilter(&HSTRING::from(all), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        }
        let env = env.clone();
        w.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, a| match a {
                Some(a) => a.SetResponse(&env.CreateWebResourceResponse(None, 403, w!("Blocked"), PCWSTR::null())?),
                None => Ok(()),
            })),
            &mut tok,
        )?;
        let b = bus.clone();
        w.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // Свои окна инструментам не нужны, а ссылки на справку открываются вкладкой
                if text(|p| args.Uri(p)).starts_with(HOME) {
                    return args.SetHandled(true);
                }
                let deferral = args.GetDeferral()?;
                b.send(Ev::Popup { opener: 0, background: down_ctrl(), asked: true, popup: crate::webview::Popup { args, deferral } });
                Ok(())
            })),
            &mut tok,
        )
    }
}

/// Открывает страницу инструментов. Обычной связи со страницами devtools:// движок не даёт, поэтому и тут протокол отладки
pub fn open(front: &ICoreWebView2, link: &Rc<Link>, look: &Value, private: bool, n: u64, bus: &Bus) -> Result<()> {
    let (weak, bus) = (Rc::downgrade(link), bus.clone());
    let mut tok = 0i64;
    unsafe {
        front.GetDevToolsProtocolEventReceiver(w!("Runtime.bindingCalled"))?.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, a| {
                let (Some(link), Some(a)) = (weak.upgrade(), a) else { return Ok(()) };
                let v: Value = serde_json::from_str(&text(|p| a.ParameterObjectAsJson(p))).unwrap_or_default();
                let Some(said) = v["payload"].as_str() else { return Ok(()) };
                match said.split_once(' ').unwrap_or((said, "")) {
                    ("violet:hello", _) => link.start(),
                    ("violet:ready", _) => bus.send(Ev::Tools(n, Say::Ready)),
                    ("violet:close", _) => bus.send(Ev::Tools(n, Say::Close)),
                    ("violet:place", at) => {
                        if let Ok(at) = serde_json::from_str(at) {
                            bus.send(Ev::Tools(n, Say::Place(at)));
                        }
                    }
                    _ => {
                        if let Ok(m) = serde_json::from_str(said) {
                            link.pass(m);
                        }
                    }
                }
                Ok(())
            })),
            &mut tok,
        )?;
    }
    let js = format!("({})({look}, {private})", script(JS));
    ask(front, "", "Runtime.enable", &json!({}), |_| {});
    ask(front, "", "Page.enable", &json!({}), |_| {});
    ask(front, "", "Runtime.addBinding", &json!({"name": "violetOut"}), |_| {});
    let web = front.clone();
    ask(front, "", "Page.addScriptToEvaluateOnNewDocument", &json!({"source": js}), move |_| {
        ask(&web, "", "Page.navigate", &json!({"url": format!("{HOME}bundled/devtools_app.html?ws=violet/page&can_dock=true&panel=elements")}), |_| {});
    });
    Ok(())
}

/// Убирает из меню «Поделиться», а с ним и раздел «Другие инструменты», если больше в нём ничего нет
fn tidy(items: &ICoreWebView2ContextMenuItemCollection) -> Result<()> {
    unsafe {
        let count = |items: &ICoreWebView2ContextMenuItemCollection| {
            let mut n = 0;
            items.Count(&mut n).map(|()| n)
        };
        for i in (0..count(items)?).rev() {
            let item = items.GetValueAtIndex(i)?;
            let name = text(|p| item.Name(p));
            if name == "share" {
                items.RemoveValueAtIndex(i)?;
            } else if name == "moreTools" {
                let inside = item.Children()?;
                tidy(&inside)?;
                if count(&inside)? == 0 {
                    items.RemoveValueAtIndex(i)?;
                }
            }
        }
        // Черта в конце больше ничего не отделяет
        while let Some(last) = count(items)?.checked_sub(1) {
            let mut kind = Default::default();
            items.GetValueAtIndex(last)?.Kind(&mut kind)?;
            if kind != COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
                break;
            }
            items.RemoveValueAtIndex(last)?;
        }
    }
    Ok(())
}

/// Добавляет в меню страницы «Просмотреть код». Свой пункт движка открыл бы отдельное окно, он выключен вместе с его инструментами
pub fn menu(env: &ICoreWebView2Environment, c: &ICoreWebView2Controller, id: u64, quiet: bool, bus: &Bus) -> Result<()> {
    let mut tok = 0i64;
    unsafe {
        let w = c.CoreWebView2()?;
        w.Settings()?.SetAreDevToolsEnabled(false)?;
        let (env, bus, ctl) = (env.cast::<ICoreWebView2Environment9>()?, bus.clone(), c.clone());
        w.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(
            &ContextMenuRequestedEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                let mut at = Default::default();
                a.Location(&mut at)?;
                let (mut zoom, mut scale) = (1.0, 1.0);
                ctl.ZoomFactor(&mut zoom)?;
                ctl.cast::<ICoreWebView2Controller3>()?.RasterizationScale(&mut scale)?;
                let what = What::At(f64::from(at.x) / scale / zoom, f64::from(at.y) / scale / zoom);
                let items = a.MenuItems()?;
                tidy(&items)?;
                let target = a.ContextMenuTarget()?;
                let phrase = if flag(|p| target.HasSelection(p)) { text(|p| target.SelectionText(p)).trim().to_owned() } else { String::new() };
                if !phrase.is_empty() {
                    let item = env.CreateContextMenuItem(w!("Перевести"), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)?;
                    let (b, said, mut t) = (bus.clone(), phrase.clone(), 0i64);
                    item.add_CustomItemSelected(&CustomItemSelectedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Translate(id, said.clone())); Ok(()) })), &mut t)?;
                    // Рядом с «Копировать»: выделенное обычно ради этого и щёлкают
                    let mut all = 0;
                    items.Count(&mut all)?;
                    let after = (0..all).find(|i| items.GetValueAtIndex(*i).is_ok_and(|i| text(|p| i.Name(p)) == "copy")).map_or(0, |i| i + 1);
                    items.InsertValueAtIndex(after, &item)?;
                }
                let mut count = 0;
                items.Count(&mut count)?;
                let line = env.CreateContextMenuItem(PCWSTR::null(), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR)?;
                let item = env.CreateContextMenuItem(w!("Просмотреть код"), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)?;
                let b = bus.clone();
                let mut t = 0i64;
                item.add_CustomItemSelected(&CustomItemSelectedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Inspect(id, what)); Ok(()) })), &mut t)?;
                if count > 0 {
                    items.InsertValueAtIndex(count, &line)?;
                    count += 1;
                }
                items.InsertValueAtIndex(count, &item)?;
                // Проверки не показывают меню на экране, а сразу выбирают наш пункт
                if quiet {
                    let names = (0..=count).filter_map(|i| items.GetValueAtIndex(i).ok()).map(|i| text(|p| i.Name(p)) + "|" + &text(|p| i.Label(p)));
                    eprintln!("меню: {}", names.collect::<Vec<_>>().join(", "));
                    a.SetHandled(true)?;
                    bus.send(if phrase.is_empty() { Ev::Inspect(id, what) } else { Ev::Translate(id, phrase) });
                }
                Ok(())
            })),
            &mut tok,
        )
    }
}

/// Сайт сам развернул что-то на весь экран, например видео
pub fn wide(web: &ICoreWebView2) -> bool {
    flag(|p| unsafe { web.ContainsFullScreenElement(p) })
}
