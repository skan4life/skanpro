//! Trimming the cookies a server refused (D-145): the engine is asked
//! which cookies it sends with the page, `cookie_fix::plan` picks which to
//! drop, and the engine drops them.

use skanpro_core::cookie_fix::{self, Crumb, Step, Trimmed};
use std::cell::RefCell;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Cookie, ICoreWebView2CookieList, ICoreWebView2CookieManager, ICoreWebView2_2};
use webview2_com::{take_pwstr, GetCookiesCompletedHandler};
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use wry::{WebView, WebViewExtWindows};

/// Drop the cookies the engine sends with `url` that `step` calls for
/// (`said`: the server's answer spoke of headers or cookies). `done` runs
/// on this thread with the account, or None when the engine could not say
/// which cookies it sends.
pub fn trim_cookies(webview: &WebView, url: &str, step: Step, said: bool, done: Box<dyn FnOnce(Option<Trimmed>)>) {
    let done = Rc::new(RefCell::new(Some(done)));
    let answer_to = done.clone();
    let manager = unsafe { webview.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_2>()).and_then(|core| core.CookieManager()) };
    let asked = manager.and_then(|manager| {
        let deleting = manager.clone();
        let handler = GetCookiesCompletedHandler::create(Box::new(move |result, list| {
            let account = result.ok().and(list).and_then(|list| unsafe { drop_from(&deleting, &list, step, said) });
            if let Some(done) = answer_to.borrow_mut().take() {
                done(account);
            }
            Ok(())
        }));
        unsafe { manager.GetCookies(&HSTRING::from(url), &handler) }
    });
    if let Err(e) = asked {
        eprintln!("skanpro: the engine would not say which cookies it sends: {e}");
        if let Some(done) = done.borrow_mut().take() {
            done(None);
        }
    }
}

unsafe fn drop_from(manager: &ICoreWebView2CookieManager, list: &ICoreWebView2CookieList, step: Step, said: bool) -> Option<Trimmed> {
    unsafe {
        let mut count = 0u32;
        list.Count(&mut count).ok()?;
        let mut cookies: Vec<ICoreWebView2Cookie> = Vec::new();
        let mut crumbs = Vec::new();
        for i in 0..count {
            let Ok(cookie) = list.GetValueAtIndex(i) else { continue };
            let (mut name, mut value, mut server_only) = (PWSTR::null(), PWSTR::null(), BOOL::default());
            if cookie.Name(&mut name).is_err() || cookie.Value(&mut value).is_err() || cookie.IsHttpOnly(&mut server_only).is_err() {
                continue;
            }
            crumbs.push(Crumb::new(&take_pwstr(name), &take_pwstr(value), server_only.as_bool()));
            cookies.push(cookie);
        }
        let (drop, mut account) = cookie_fix::trim(&crumbs, step, said);
        let mut failed = 0;
        for i in drop {
            if manager.DeleteCookie(&cookies[i]).is_err() {
                failed += 1;
            }
        }
        if failed > 0 {
            eprintln!("skanpro: {failed} cookies would not go");
            account.dropped -= failed;
        }
        Some(account)
    }
}
