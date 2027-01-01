//! Всплывающее окно расширения: своя страница движка поверх сайта и подсказка расширению, над какой вкладкой она висит.
use std::rc::Rc;

use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::Foundation::HWND,
    core::{HSTRING, Interface, Result},
};

use crate::webview::{Bus, Ev, create, down_ctrl, keys, script, text};

pub enum Say {
    Made(Result<ICoreWebView2Controller>),
    /// Фоновый скрипт предупреждён, можно открывать само окно
    Warned,
    /// Сколько места нужно содержимому
    Size(f64, f64),
    /// Содержимое готово к показу
    Ready,
    /// Фокус ушёл: щёлкнули мимо
    Close,
    /// Расширение закрыло своё окно само
    Done,
}

/// Вкладка, над которой висит окно
#[derive(Clone)]
pub struct Over {
    pub url: String,
    pub title: String,
}

const WHERE_JS: &str = include_str!("../ui/where.js");
const BUBBLE_JS: &str = include_str!("../ui/bubble.js");

/// `n` — номер окна: сообщения от уже закрытых отбрасываются
pub fn create_bubble(env: &ICoreWebView2Environment, host: HWND, n: u64, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    create(env, host, false, move |c| {
        let c = c.and_then(|c| setup(&c, n, &bus).map(|()| c));
        bus.send(Ev::Bubble(n, Say::Made(c)));
    })
}

fn setup(c: &ICoreWebView2Controller, n: u64, bus: &Bus) -> Result<()> {
    let mut tok = 0i64;
    unsafe {
        keys(c, bus)?;
        let b = bus.clone();
        c.add_LostFocus(&FocusChangedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Bubble(n, Say::Close)); Ok(()) })), &mut tok)?;
        let w = c.CoreWebView2()?;
        // Инструменты движка открылись бы отдельным окном
        w.Settings()?.SetAreDevToolsEnabled(false)?;
        crate::down::watch(&w, crate::down::bubble_page(n), false, bus)?;
        let b = bus.clone();
        w.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| { b.send(Ev::Bubble(n, Say::Done)); Ok(()) })), &mut tok)?;
        let b = bus.clone();
        w.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
                let said = a.map_or(String::new(), |a| text(|p| a.TryGetWebMessageAsString(p)));
                if said == "violet:ready" {
                    b.send(Ev::Bubble(n, Say::Ready));
                } else if let Some((w, h)) = said.strip_prefix("violet:size:").and_then(|s| s.split_once(','))
                    && let (Ok(w), Ok(h)) = (w.parse(), h.parse())
                {
                    b.send(Ev::Bubble(n, Say::Size(w, h)));
                }
                Ok(())
            })),
            &mut tok,
        )?;
        // Всё, что окно открывает наружу, становится вкладкой
        let b = bus.clone();
        w.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let deferral = args.GetDeferral()?;
                b.send(Ev::Popup { opener: 0, background: down_ctrl(), asked: true, popup: crate::webview::Popup { args, deferral } });
                Ok(())
            })),
            &mut tok,
        )
    }
}

/// Готовит страницу и открывает её. `root` — адрес расширения со слешем на конце
pub fn open(web: &ICoreWebView2, root: &str, page: &str, over: &Over, worker: bool, calm: bool, edge: &str, n: u64, bus: &Bus) -> Result<()> {
    let own = format!("{root}{page}");
    let hint = format!("({})({}, {}, {})", script(WHERE_JS), json!(over.url), json!(over.title), json!(own));
    unsafe {
        web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(&hint), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(format!("({})({calm}, {})", script(BUBBLE_JS), json!(edge))), &{
            // Открывать страницу можно, только когда движок принял скрипты: иначе она успеет загрузиться без них
            let (web, bus, first) = (web.clone(), bus.clone(), format!("{root}manifest.json"));
            AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, _| {
                if worker {
                    return web.Navigate(&HSTRING::from(&first));
                }
                bus.send(Ev::Bubble(n, Say::Warned));
                Ok(())
            }))
        })?;
        if !worker {
            return Ok(());
        }
        // Фоновый скрипт нужно предупредить раньше, чем окно его о чём-нибудь спросит.
        // Для этого сначала открываем пустяковую страницу того же расширения
        let (bus, root2) = (bus.clone(), root.to_owned());
        let mut tok = 0i64;
        let mut first = true;
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |w, _| {
                if std::mem::take(&mut first)
                    && let Some(w) = w
                {
                    warn(w, Rc::new((root2.clone(), hint.clone(), n, bus.clone())), 8);
                }
                Ok(())
            })),
            &mut tok,
        )
    }
}

/// Команда протокола отладки; ответ приходит в `then`
pub fn ask(web: &ICoreWebView2, session: &str, method: &str, params: &Value, then: impl FnOnce(Value) + 'static) {
    let h = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, answer| {
        then(r.ok().and_then(|()| serde_json::from_str(&answer).ok()).unwrap_or_default());
        Ok(())
    }));
    let (method, params) = (HSTRING::from(method), HSTRING::from(params.to_string()));
    // При ошибке ответа не будет; окно тогда откроется по времени
    let _ = unsafe {
        if session.is_empty() {
            web.CallDevToolsProtocolMethod(&method, &params, &h)
        } else {
            web.cast::<ICoreWebView2_11>().and_then(|w| w.CallDevToolsProtocolMethodForSession(&HSTRING::from(session), &method, &params, &h))
        }
    };
}

/// Будит фоновый скрипт, если он спит, и подменяет в нём поиск активной вкладки
fn warn(web: ICoreWebView2, job: Rc<(String, String, u64, Bus)>, tries: u32) {
    let done = |job: &(String, String, u64, Bus)| job.3.send(Ev::Bubble(job.2, Say::Warned));
    if tries == 0 {
        return done(&job);
    }
    let w = web.clone();
    ask(&web, "", "Target.getTargets", &json!({"filter": [{}]}), move |v| {
        let list = v["targetInfos"].as_array().cloned().unwrap_or_default();
        let found = list.iter().find(|t| matches!(t["type"].as_str(), Some("service_worker" | "background_page")) && t["url"].as_str().is_some_and(|u| u.starts_with(&job.0)));
        let Some(id) = found.map(|t| t["targetId"].clone()) else {
            let wake = "navigator.serviceWorker?.getRegistration().then((r) => r?.active?.postMessage(0)).catch(() => {}).then(() => new Promise((f) => setTimeout(f, 40)))";
            let again = w.clone();
            return ask(&w, "", "Runtime.evaluate", &json!({"expression": wake, "awaitPromise": true}), move |_| warn(again, job, tries - 1));
        };
        let w2 = w.clone();
        ask(&w, "", "Target.attachToTarget", &json!({"targetId": id, "flatten": true}), move |v| {
            let session = v["sessionId"].as_str().unwrap_or("").to_owned();
            if session.is_empty() {
                return done(&job);
            }
            let w3 = w2.clone();
            ask(&w2, &session.clone(), "Runtime.evaluate", &json!({"expression": job.1}), move |_| {
                // Подключённый отладчик не дал бы скрипту уснуть
                ask(&w3, "", "Target.detachFromTarget", &json!({"sessionId": session}), |_| {});
                done(&job);
            });
        });
    });
}

/// "go" — содержимое появляется, "leave" — уходит
pub fn play(web: &ICoreWebView2, what: &str) {
    let js = format!("window[Symbol.for('violet')]?.{what}()");
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(js), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())))) };
}
