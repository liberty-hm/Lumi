//! Поиск по открытой странице. Окошко движка не показываем: ищут прямо в адресной строке.
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{HSTRING, Interface, Result};

use crate::webview::{Bus, Ev};

fn tell(f: &ICoreWebView2Find, id: u64, bus: &Bus) {
    let (mut n, mut at) = (0, 0);
    if unsafe { f.MatchCount(&mut n).and_then(|()| f.ActiveMatchIndex(&mut at)) }.is_ok() {
        bus.send(Ev::Found(id, n, at));
    }
}

/// Поиск этой вкладки; о найденном сообщает событием
pub fn attach(web: &ICoreWebView2, id: u64, bus: &Bus) -> Result<ICoreWebView2Find> {
    let mut tok = 0i64;
    unsafe {
        let f = web.cast::<ICoreWebView2_28>()?.Find()?;
        let b = bus.clone();
        f.add_MatchCountChanged(&FindMatchCountChangedEventHandler::create(Box::new(move |f, _| { if let Some(f) = f { tell(&f, id, &b); } Ok(()) })), &mut tok)?;
        let b = bus.clone();
        f.add_ActiveMatchIndexChanged(&FindActiveMatchIndexChangedEventHandler::create(Box::new(move |f, _| { if let Some(f) = f { tell(&f, id, &b); } Ok(()) })), &mut tok)?;
        Ok(f)
    }
}

pub fn start(env: &ICoreWebView2Environment, f: &ICoreWebView2Find, what: &str, id: u64, bus: &Bus) -> Result<()> {
    unsafe {
        f.Stop()?;
        let o = env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
        o.SetFindTerm(&HSTRING::from(what))?;
        o.SetSuppressDefaultFindDialog(true)?;
        o.SetShouldHighlightAllMatches(true)?;
        let (b, own) = (bus.clone(), f.clone());
        f.Start(&o, &FindStartCompletedHandler::create(Box::new(move |_| { tell(&own, id, &b); Ok(()) })))
    }
}
