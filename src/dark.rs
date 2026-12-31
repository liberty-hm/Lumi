//! Тёмный режим сайтов: скрипт `ui/dark.js` с библиотекой Dark Reader внутри и доставка чужих стилей.
use std::{
    collections::{HashMap, VecDeque},
    sync::{OnceLock, mpsc::{Receiver, Sender, channel}},
};

use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{HSTRING, Result};

use crate::{
    crx,
    webview::{Bus, Ev, script},
};

const DARK_JS: &str = include_str!("../ui/dark.js");
const READER: &str = include_str!("../vendor/darkreader.js");
/// Сколько стилей скачиваем одновременно и сколько помним
const AT_ONCE: usize = 8;
const KEEP: usize = 80;

/// Библиотека получает свои `chrome` и `console`: настоящие она бы дополнила, и сайт это заметил бы
fn code(cfg: &Value) -> HSTRING {
    static LIB: OnceLock<String> = OnceLock::new();
    let lib = LIB.get_or_init(|| {
        // Стили библиотеки получают пропуск сайта (nonce), если он у него есть
        let reader = READER.replace("document.createElement(\"style\")", "newStyle()");
        format!(
            "() => {{ const newStyle = () => {{ const e = document.createElement(\"style\"), pass = document.querySelector(\"style[nonce], link[nonce], script[nonce]\")?.nonce; if (pass) e.nonce = pass; return e; }}; const exports = {{}}, module = {{}}, define = undefined, chrome = {{}}, mute = () => {{}}, console = {{ log: mute, info: mute, warn: mute, error: mute, assert: mute, trace: mute }};\n{reader}\nreturn exports; }}"
        )
    });
    HSTRING::from(format!("({})({cfg}, {lib})", script(DARK_JS).trim()))
}

/// Подключает режим ко всем следующим страницам вкладки; `then` выполняется, когда скрипт точно на месте
pub fn add(web: &ICoreWebView2, id: u64, cfg: &Value, bus: &Bus, then: impl FnOnce() + 'static) -> Result<()> {
    let bus = bus.clone();
    let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, key| {
        bus.send(Ev::Dark(id, key));
        then();
        Ok(())
    }));
    unsafe { web.AddScriptToExecuteOnDocumentCreated(&code(cfg), &done) }
}

/// Сообщает режим странице. Если её загрузили без скрипта, он приходит сейчас; `open` — страница уже на экране, меняем её плавно
pub fn tell(web: &ICoreWebView2, cfg: &Value, open: bool) {
    let ask = format!("(() => {{ const f = window[Symbol.for('violet.dark')]; if (f?.page !== document) return 0; f({cfg}); return 1; }})()");
    let (page, mut live) = (web.clone(), cfg.clone());
    live["live"] = open.into();
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, r| {
        if r == "0" && live["on"] == true {
            unsafe { page.ExecuteScript(&code(&live), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))))? };
        }
        Ok(())
    }));
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(ask), &done) };
}

/// Стили с чужих адресов: страница прочитать их не может, поэтому скачиваем сами — без cookies и только CSS
pub struct Styles {
    known: VecDeque<(String, Option<String>)>,
    /// Кто ждёт этот адрес: вкладка и номер просьбы
    waiting: HashMap<String, Vec<(u64, u64)>>,
    queue: VecDeque<String>,
    busy: usize,
    tx: Sender<(String, Option<String>)>,
    rx: Receiver<(String, Option<String>)>,
}

impl Styles {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self { known: VecDeque::new(), waiting: HashMap::new(), queue: VecDeque::new(), busy: 0, tx, rx }
    }

    /// Просьба вида `номер:адрес`; ответ сразу, если стиль уже скачан
    pub fn ask(&mut self, tab: u64, what: &str, bus: &Bus) -> Option<Value> {
        let (n, url) = what.split_once(':')?;
        let n: u64 = n.parse().ok()?;
        if !public(url) || self.queue.len() > 200 {
            return Some(answer(n, None));
        }
        if let Some((_, css)) = self.known.iter().find(|(u, _)| u == url) {
            return Some(answer(n, css.as_deref()));
        }
        let who = self.waiting.entry(url.into()).or_default();
        who.push((tab, n));
        if who.len() == 1 {
            self.queue.push_back(url.into());
        }
        self.start(bus);
        None
    }

    fn start(&mut self, bus: &Bus) {
        while self.busy < AT_ONCE
            && let Some(url) = self.queue.pop_front()
        {
            self.busy += 1;
            let (tx, wake) = (self.tx.clone(), bus.waker());
            std::thread::spawn(move || {
                let css = crx::css(&url);
                let _ = tx.send((url, css));
                let _ = wake.send_event(());
            });
        }
    }

    /// Готовые ответы: вкладка и сообщение для неё
    pub fn ready(&mut self, bus: &Bus) -> Vec<(u64, Value)> {
        let mut out = vec![];
        while let Ok((url, css)) = self.rx.try_recv() {
            self.busy -= 1;
            out.extend(self.waiting.remove(&url).into_iter().flatten().map(|(tab, n)| (tab, answer(n, css.as_deref()))));
            self.known.push_back((url, css));
            if self.known.len() > KEEP {
                self.known.pop_front();
            }
        }
        self.start(bus);
        out
    }
}

/// Обычный адрес в интернете. Роутер, соседние компьютеры и программы на этом компьютере страницам через нас недоступны
fn public(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").trim_end_matches('.').to_ascii_lowercase();
    let zone = host.rsplit('.').next().unwrap_or("");
    url.len() < 4000
        && host.contains('.')
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && zone.bytes().any(|b| b.is_ascii_alphabetic())
        && !zone.starts_with("0x")
        && !["local", "localhost", "internal", "lan", "home", "corp", "test"].contains(&zone)
        && !host.ends_with(".home.arpa")
}

fn answer(n: u64, css: Option<&str>) -> Value {
    json!({"violetCss": n, "text": css})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses() {
        for u in ["https://cdn.example.com/a.css?v=1", "https://xn--e1afmkfd.xn--p1ai/s.css"] {
            assert!(public(u), "{u}");
        }
        for u in ["http://example.com/a.css", "https://192.168.1.1/a.css", "https://localhost/a.css", "https://router/a.css", "https://nas.local/a", "https://a.com:8443/x", "https://me@a.com/x", "https://[::1]/x", "https://0x7f000001/", "https://1.0x1/"] {
            assert!(!public(u), "{u}");
        }
    }

    #[test]
    fn library_is_patched() {
        // Обновление библиотеки не должно незаметно убрать место, куда подставляется пропуск сайта
        assert_eq!(READER.matches("document.createElement(\"style\")").count(), 2);
    }
}
