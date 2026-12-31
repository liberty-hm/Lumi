//! Загрузки: движок качает сам, а список, паузу и открытие файлов ведёт Lumi. Окно загрузок движка не появляется.
use std::{cell::Cell, path::Path, time::{Duration, Instant}};

use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, Interface, PCWSTR, Result, w},
};

use crate::{
    crx, input,
    store::Store,
    webview::{Bus, Ev, flag, text},
};

pub enum Say {
    /// Началась новая: вкладка, откуда она, и инкогнито ли это
    New { tab: u64, private: bool, op: ICoreWebView2DownloadOperation },
    /// Что-то скачалось
    More(u64),
    /// Закончилась, прервалась, встала на паузу или пошла снова
    Turn(u64),
    /// Страница отдала пакет расширения из магазина: его ставим сами
    Pack(u64, String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Run,
    Pause,
    Done,
    Fail,
}

pub struct Down {
    id: u64,
    /// Страница, с которой началась: закрыть её раньше времени — оборвать и загрузку
    page: u64,
    op: Option<ICoreWebView2DownloadOperation>,
    path: String,
    url: String,
    total: i64,
    got: i64,
    step: Step,
    why: String,
    private: bool,
    /// Файла на прежнем месте уже нет
    gone: bool,
    /// Байт в секунду и точка, от которой считаем дальше
    speed: f64,
    mark: (Instant, i64),
}

#[derive(Default)]
pub struct Downs {
    list: Vec<Down>,
    next: u64,
    /// В этом запуске уже что-то скачивали: кнопка на виду
    pub used: bool,
}

const KEEP: usize = 30;

/// Номер страницы для всплывающего окна расширения; с номерами вкладок не совпадёт
pub fn bubble_page(n: u64) -> u64 {
    1 << 63 | n
}

/// Забирает загрузки страницы себе. `tab` — номер вкладки или `bubble_page`
pub fn watch(web: &ICoreWebView2, tab: u64, private: bool, bus: &Bus) -> Result<()> {
    let (bus, mut tok) = (bus.clone(), 0i64);
    let h = DownloadStartingEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        unsafe {
            a.SetHandled(true)?;
            let op = a.DownloadOperation()?;
            if let Some(id) = pack(&text(|p| op.Uri(p))) {
                a.SetCancel(true)?;
                bus.send(Ev::Down(Say::Pack(tab, id)));
            } else {
                bus.send(Ev::Down(Say::New { tab, private, op }));
            }
        }
        Ok(())
    }));
    unsafe { web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&h, &mut tok) }
}

/// Номер расширения, если это пакет из магазина Chrome
fn pack(url: &str) -> Option<String> {
    if !url.starts_with("https://") || !matches!(input::host(url), "clients2.google.com" | "clients2.googleusercontent.com") {
        return None;
    }
    let name = url.split(['?', '#']).next()?.rsplit('/').next()?.strip_suffix(".crx")?;
    name.get(..32).map(str::to_ascii_lowercase).filter(|id| crx::is_id(id))
}

/// Почему прервалась; `None` — человек поставил на паузу
fn reason(r: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> Option<&'static str> {
    Some(match r {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => return None,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "Отменено",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN => "Прервано: браузер закрылся",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "Не хватает места на диске",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => "Нет доступа к папке загрузок",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG => "Слишком длинное имя файла",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE => "Файл слишком большой для этого диска",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS => "Остановлено: файл опасен",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "Остановлено защитой Windows",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT => "Пропала связь",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN => "Сайт не разрешил скачать",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT => "Такого файла на сайте нет",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNEXPECTED_RESPONSE
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH => "Сайт оборвал загрузку",
        _ => "Не удалось скачать",
    })
}

fn number(get: impl FnOnce(*mut i64) -> Result<()>) -> i64 {
    let mut n = 0;
    let _ = get(&mut n);
    n
}

impl Down {
    fn active(&self) -> bool {
        matches!(self.step, Step::Run | Step::Pause)
    }

    fn name(&self) -> &str {
        self.path.rsplit(['\\', '/']).next().unwrap_or("")
    }

    fn read(&mut self) {
        let Some(op) = &self.op else { return };
        let (mut state, mut why) = (COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE);
        unsafe {
            // Имя могли выбрать уже после начала, в окне «Сохранить как»
            let path = text(|p| op.ResultFilePath(p));
            if !path.is_empty() {
                self.path = path;
            }
            self.total = number(|p| op.TotalBytesToReceive(p));
            self.got = number(|p| op.BytesReceived(p));
            let _ = op.State(&mut state);
            let _ = op.InterruptReason(&mut why);
        }
        self.step = match state {
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => Step::Done,
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => match reason(why) {
                None => Step::Pause,
                Some(w) => {
                    self.why = w.into();
                    Step::Fail
                }
            },
            _ => Step::Run,
        };
        let past = self.mark.0.elapsed().as_secs_f64();
        if self.step != Step::Run {
            (self.speed, self.mark) = (0.0, (Instant::now(), self.got));
        } else if past >= 0.5 {
            let now = (self.got - self.mark.1).max(0) as f64 / past;
            // Сглаживаем, чтобы оставшееся время не прыгало
            self.speed = if self.speed > 0.0 { self.speed * 0.7 + now * 0.3 } else { now };
            self.mark = (Instant::now(), self.got);
        }
        if self.step == Step::Done || (self.step == Step::Fail && !self.resumable()) {
            self.op = None;
        }
    }

    fn resumable(&self) -> bool {
        self.op.as_ref().is_some_and(|op| flag(|p| unsafe { op.CanResume(p) }))
    }

    fn json(&self) -> Value {
        let left = (self.step == Step::Run && self.speed > 1.0 && self.total > self.got).then(|| ((self.total - self.got) as f64 / self.speed).ceil());
        let again = self.step == Step::Fail && (self.op.is_some() || self.url.starts_with("http"));
        json!({
            "id": self.id, "name": self.name(), "from": input::host(self.url.strip_prefix("blob:").unwrap_or(&self.url)), "total": self.total, "got": self.got, "left": left, "why": self.why, "gone": self.gone, "again": again,
            "step": match self.step { Step::Run => "run", Step::Pause => "pause", Step::Done => "done", Step::Fail => "fail" },
        })
    }
}

impl Downs {
    pub fn load(store: &Store) -> Self {
        let mut all = Self::default();
        let saved: Vec<Value> = store.get("downs").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        for v in saved {
            let field = |k: &str| v[k].as_str().unwrap_or("").to_owned();
            let (why, got) = (field("why"), v["got"].as_i64().unwrap_or(0));
            let step = if why.is_empty() { Step::Done } else { Step::Fail };
            all.next += 1;
            all.list.push(Down { id: all.next, page: 0, op: None, path: field("path"), url: field("url"), total: got, got, step, why, private: false, gone: false, speed: 0.0, mark: (Instant::now(), 0) });
        }
        all
    }

    pub fn save(&self, store: &Store, keep: bool) {
        // Адреса вида data: содержат весь файл, помнить их незачем
        let list: Vec<Value> = self.list.iter().filter(|d| keep && !d.private).map(|d| {
            let why = if d.active() { "Прервано: браузер закрылся" } else if d.step == Step::Fail { &d.why } else { "" };
            json!({"path": d.path, "url": if d.url.starts_with("data:") { "" } else { &d.url }, "got": d.got, "why": why})
        }).collect();
        let _ = store.set("downs", &Value::from(list).to_string());
    }

    pub fn add(&mut self, page: u64, op: ICoreWebView2DownloadOperation, private: bool, bus: &Bus) {
        self.next += 1;
        let id = self.next;
        let mut tok = 0i64;
        // Движок сообщает о каждом куске; чаще пяти раз в секунду показывать их незачем
        let (b, last) = (bus.clone(), Cell::new(None::<Instant>));
        let more = BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
            if last.get().is_none_or(|t| t.elapsed() > Duration::from_millis(200)) {
                last.set(Some(Instant::now()));
                b.send(Ev::Down(Say::More(id)));
            }
            Ok(())
        }));
        let b = bus.clone();
        let turn = StateChangedEventHandler::create(Box::new(move |_, _| {
            b.send(Ev::Down(Say::Turn(id)));
            Ok(())
        }));
        unsafe {
            let _ = op.add_BytesReceivedChanged(&more, &mut tok);
            let _ = op.add_StateChanged(&turn, &mut tok);
        }
        let url = text(|p| unsafe { op.Uri(p) });
        let mut d = Down { id, page, op: Some(op), path: String::new(), url, total: 0, got: 0, step: Step::Run, why: String::new(), private, gone: false, speed: 0.0, mark: (Instant::now(), 0) };
        d.read();
        self.list.insert(0, d);
        self.used = true;
        while self.list.len() > KEEP && let Some(old) = self.list.iter().rposition(|d| !d.active()) {
            self.list.remove(old);
        }
    }

    fn get(&mut self, id: u64) -> Option<&mut Down> {
        self.list.iter_mut().find(|d| d.id == id)
    }

    /// Перечитывает состояние; если загрузка только что закончилась или прервалась, возвращает её описание
    pub fn read(&mut self, id: u64) -> Option<Value> {
        let d = self.get(id)?;
        let was = d.active();
        d.read();
        (was && !d.active() && d.why != "Отменено").then(|| d.json())
    }

    pub fn json(&self) -> Vec<Value> {
        self.list.iter().map(Down::json).collect()
    }

    /// Проверяет, на месте ли скачанные файлы
    pub fn look(&mut self) {
        for d in self.list.iter_mut().filter(|d| d.step == Step::Done) {
            d.gone = !Path::new(&d.path).exists();
        }
    }

    /// Сколько ещё не закончено
    pub fn active(&self) -> usize {
        self.list.iter().filter(|d| d.active()).count()
    }

    /// Эта страница ещё качает
    pub fn holds(&self, page: u64) -> bool {
        self.list.iter().any(|d| d.page == page && d.active())
    }

    pub fn pause(&mut self, id: u64, on: bool) {
        if let Some(op) = self.get(id).and_then(|d| d.op.as_ref()) {
            let _ = unsafe { if on { op.Pause() } else { op.Resume() } };
        }
    }

    pub fn cancel(&mut self, id: u64) {
        if let Some(d) = self.get(id)
            && let Some(op) = &d.op
        {
            let _ = unsafe { op.Cancel() };
        }
    }

    /// Продолжает прерванную. Если продолжить нельзя, убирает её из списка и возвращает адрес, чтобы скачать заново
    pub fn again(&mut self, id: u64) -> Option<String> {
        let at = self.list.iter().position(|d| d.id == id && d.step == Step::Fail)?;
        if let Some(op) = self.list[at].op.as_ref().filter(|_| self.list[at].resumable())
            && unsafe { op.Resume() }.is_ok()
        {
            self.list[at].why.clear();
            return None;
        }
        self.list[at].url.starts_with("http").then(|| self.list.remove(at).url)
    }

    /// Убирает из списка одну законченную или все; сами файлы остаются
    pub fn forget(&mut self, id: Option<u64>) {
        self.list.retain(|d| d.active() || id.is_some_and(|id| id != d.id));
    }

    /// Последняя вкладка инкогнито закрыта
    pub fn forget_private(&mut self) -> bool {
        let n = self.list.len();
        self.list.retain(|d| !d.private || d.active());
        self.list.len() != n
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Путь скачанного файла, если он на месте
    pub fn file(&mut self, id: u64) -> Option<String> {
        let d = self.get(id).filter(|d| d.step == Step::Done)?;
        d.gone = !Path::new(&d.path).exists();
        (!d.gone).then(|| d.path.clone())
    }
}

/// Открывает файл или папку; `select` — показать файл в его папке. Проводник бывает задумчив, поэтому в отдельном потоке
pub fn open(path: String, select: bool) {
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if select {
            ShellExecuteW(None, w!("open"), w!("explorer.exe"), &HSTRING::from(format!("/select,\"{path}\"")), PCWSTR::null(), SW_SHOWNORMAL);
        } else {
            ShellExecuteW(None, PCWSTR::null(), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        }
        if com.is_ok() {
            CoUninitialize();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_packs_are_ours() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(pack(&format!("https://clients2.googleusercontent.com/crx/blobs/abc/{}_1_1.crx", id.to_uppercase())).as_deref(), Some(id));
        assert_eq!(pack(&format!("https://evil.example/{id}.crx")), None);
        assert_eq!(pack("https://clients2.google.com/file.crx"), None);
    }
}
