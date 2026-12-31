//! Вопросы сайтов: доступ к камере и прочему, сообщения страницы, вход по паролю. Окна движка не появляются, спрашивает сам Lumi.
use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{HSTRING, Interface, Result};

use crate::{
    input,
    profile,
    webview::{Bus, Ev, text},
};

pub enum What {
    Allow(ICoreWebView2PermissionRequestedEventArgs, i32),
    Talk(ICoreWebView2ScriptDialogOpeningEventArgs, COREWEBVIEW2_SCRIPT_DIALOG_KIND),
    Login(ICoreWebView2BasicAuthenticationRequestedEventArgs),
}

/// Страница ждёт ответа. Без ответа вопрос не пропадает: тогда это отказ
pub struct Ask {
    pub n: u64,
    pub tab: u64,
    url: String,
    what: What,
    hold: Option<ICoreWebView2Deferral>,
}

/// Чем ответили
#[derive(Default)]
pub struct Answer {
    pub yes: bool,
    /// Запомнить для этого сайта
    pub keep: bool,
    pub text: String,
    pub password: String,
}

/// Что просит сайт; `None` — движок решает сам и ничего не показывает
fn want(kind: i32) -> Option<&'static str> {
    Some(match COREWEBVIEW2_PERMISSION_KIND(kind) {
        COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => return None,
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "Камера",
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "Микрофон",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "Твоё местоположение",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "Уведомления",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "Чтение буфера обмена",
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "Скачивание нескольких файлов подряд",
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "Изменение файлов на компьютере",
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "Список шрифтов компьютера",
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "Датчики движения",
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "Музыкальные устройства MIDI",
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "Расстановка окон на экранах",
        _ => "Дополнительный доступ",
    })
}

pub fn watch(web: &ICoreWebView2, tab: u64, bus: &Bus) -> Result<()> {
    let mut tok = 0i64;
    unsafe {
        web.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
        let b = bus.clone();
        web.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            a.PermissionKind(&mut kind)?;
            if want(kind.0).is_some() {
                let (url, hold) = (text(|p| a.Uri(p)), a.GetDeferral()?);
                b.send(Ev::Ask(Ask { n: 0, tab, url, what: What::Allow(a, kind.0), hold: Some(hold) }));
            }
            Ok(())
        })), &mut tok)?;
        let b = bus.clone();
        web.add_ScriptDialogOpening(&ScriptDialogOpeningEventHandler::create(Box::new(move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
            a.Kind(&mut kind)?;
            let (url, hold) = (text(|p| a.Uri(p)), a.GetDeferral()?);
            b.send(Ev::Ask(Ask { n: 0, tab, url, what: What::Talk(a, kind), hold: Some(hold) }));
            Ok(())
        })), &mut tok)?;
        let b = bus.clone();
        web.cast::<ICoreWebView2_10>()?.add_BasicAuthenticationRequested(&BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let (url, hold) = (text(|p| a.Uri(p)), a.GetDeferral()?);
            b.send(Ev::Ask(Ask { n: 0, tab, url, what: What::Login(a), hold: Some(hold) }));
            Ok(())
        })), &mut tok)
    }
}

impl Ask {
    /// Обычное сообщение страницы: если их слишком много, их можно заглушить
    pub fn chatter(&self) -> bool {
        matches!(self.what, What::Talk(_, k) if k != COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD)
    }

    /// Страница стоит и ждёт; вопрос о доступе её не останавливает
    pub fn stops(&self) -> bool {
        !matches!(self.what, What::Allow(..))
    }

    pub fn json(&self) -> Value {
        // Длинное сообщение не должно вытеснить кнопки
        let short = |s: String| s.chars().take(1200).collect::<String>();
        let mut v = match &self.what {
            What::Allow(_, kind) => json!({"kind": "allow", "say": want(*kind)}),
            What::Talk(a, k) => json!({
                "kind": match *k { COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => "alert", COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => "confirm", COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => "prompt", _ => "leave" },
                "say": short(text(|p| unsafe { a.Message(p) })), "text": short(text(|p| unsafe { a.DefaultText(p) })),
            }),
            // Незашифрованный вход видят все по дороге
            What::Login(_) => json!({"kind": "login", "open": !self.url.starts_with("https://")}),
        };
        v["n"] = self.n.into();
        v["from"] = input::host(&self.url).into();
        v
    }

    fn done(&mut self, a: Answer) -> Result<()> {
        let Some(hold) = self.hold.take() else { return Ok(()) };
        let set = unsafe {
            match &self.what {
                What::Allow(args, _) => {
                    let _ = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>().and_then(|x| x.SetSavesInProfile(a.keep));
                    args.SetState(if a.yes { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })
                }
                What::Talk(args, _) if a.yes => args.SetResultText(&HSTRING::from(a.text)).and_then(|()| args.Accept()),
                What::Talk(..) => Ok(()),
                What::Login(args) if a.yes => args.Response().and_then(|r| r.SetUserName(&HSTRING::from(a.text)).and_then(|()| r.SetPassword(&HSTRING::from(a.password)))),
                What::Login(args) => args.SetCancel(true),
            }
        };
        unsafe { hold.Complete() }.and(set)
    }

    pub fn answer(mut self, a: Answer) {
        let _ = self.done(a);
    }
}

impl Drop for Ask {
    fn drop(&mut self) {
        let _ = self.done(Answer::default());
    }
}

/// Что сайтам уже разрешено и запрещено
pub fn rights(web: &ICoreWebView2, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    let done = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |_, list| {
        let (mut out, mut n) = (vec![], 0);
        if let Some(list) = list {
            unsafe {
                list.Count(&mut n)?;
                for i in 0..n {
                    let s = list.GetValueAtIndex(i)?;
                    let (mut kind, mut state) = (COREWEBVIEW2_PERMISSION_KIND::default(), COREWEBVIEW2_PERMISSION_STATE::default());
                    s.PermissionKind(&mut kind)?;
                    s.PermissionState(&mut state)?;
                    let from = text(|p| s.PermissionOrigin(p));
                    if let Some(say) = want(kind.0).filter(|_| from.starts_with("http")) {
                        out.push(json!({"from": from, "kind": kind.0, "say": say, "yes": state == COREWEBVIEW2_PERMISSION_STATE_ALLOW}));
                    }
                }
            }
        }
        bus.send(Ev::Rights(out.into()));
        Ok(())
    }));
    unsafe { profile::profile::<ICoreWebView2Profile4>(web)?.GetNonDefaultPermissionSettings(&done) }
}

/// Сайт снова будет спрашивать
pub fn forget(web: &ICoreWebView2, kind: i32, from: &str, bus: &Bus) -> Result<()> {
    let (web2, bus) = (web.clone(), bus.clone());
    let done = SetPermissionStateCompletedHandler::create(Box::new(move |_| rights(&web2, &bus)));
    unsafe { profile::profile::<ICoreWebView2Profile4>(web)?.SetPermissionState(COREWEBVIEW2_PERMISSION_KIND(kind), &HSTRING::from(from), COREWEBVIEW2_PERMISSION_STATE_DEFAULT, &done) }
}
