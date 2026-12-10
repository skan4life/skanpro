//! The window's side of the feedback corner (D-190): the page
//! `skanpro://feedback` says what the person does, the pictures they add
//! are kept here (made ready on other threads), and the form goes to the
//! relay from a thread of its own (`crate::feedback`).

use super::*;
use crate::feedback::{self, News, Picture, Sent, System};
use base64::Engine as _;

#[derive(Default)]
pub(super) struct Corner {
    /// The pictures added, in order, each with its number.
    pictures: Vec<(u32, Picture)>,
    next: u32,
    /// What the page in front showed when the corner was opened, and its
    /// site: offered on the page, never sent unless the person adds it.
    shot: Option<(Picture, String)>,
    /// Pictures being made ready.
    making: usize,
    /// A form is on its way.
    sending: bool,
}

impl App {
    /// The menu line or Alt+Shift+I: the page of the corner, with a picture
    /// of the page that was in front on offer.
    pub(super) fn open_feedback(&mut self) {
        let front = self.tabs.active();
        if front.and_then(|id| self.tabs.get(id)).is_some_and(|tab| omnibox::internal_page(&tab.url) == Some("feedback")) {
            return;
        }
        // A picture from an earlier opening is of another moment.
        self.corner.shot = None;
        let page = front.and_then(|id| self.tabs.get(id)).filter(|tab| is_web(&tab.url)).map(|tab| omnibox::host(&tab.url).unwrap_or_default());
        if let (Some(id), Some(site), Some(ui)) = (front, page, &self.ui) {
            let proxy = self.proxy.clone();
            ui.host.capture(
                id,
                Box::new(move |png| {
                    if png.is_empty() {
                        return;
                    }
                    std::thread::spawn(move || {
                        let _ = proxy.send_event(UserEvent::Feedback(Box::new(News::Shot(feedback::fit(&png).ok(), site))));
                    });
                }),
            );
        }
        self.open_internal("feedback");
    }

    pub(super) fn on_feedback(&mut self, news: News) {
        match news {
            // Kept only while the corner is open (it may have been closed
            // in the meantime).
            News::Shot(Some(picture), site) if self.tabs.tabs().iter().any(|tab| omnibox::internal_page(&tab.url) == Some("feedback")) => {
                trace::note(&format!("feedback\tshot\t{}x{}", picture.width, picture.height));
                self.corner.shot = Some((picture, site));
            }
            News::Shot(..) => {}
            News::Added(result) => {
                self.corner.making = self.corner.making.saturating_sub(1);
                match result {
                    Ok(picture) if self.corner.pictures.len() < feedback::MOST_PICTURES => {
                        trace::note(&format!("feedback\tadded\t{}\t{}", picture.mime, picture.bytes.len()));
                        self.corner.next += 1;
                        self.corner.pictures.push((self.corner.next, picture));
                    }
                    Ok(_) => self.tell_feedback(json!({ "t": "refused", "why": "full" })),
                    Err(why) => {
                        trace::note(&format!("feedback\trefused\t{}", why.key()));
                        self.tell_feedback(json!({ "t": "refused", "why": why.key() }));
                    }
                }
            }
            News::Sent(sent) => {
                self.corner.sending = false;
                match sent {
                    Sent::Done { queued } => {
                        trace::note(&format!("feedback\tsent\t{}\t{}", self.corner.pictures.len(), if queued { "queued" } else { "delivered" }));
                        self.corner.pictures.clear();
                        self.corner.shot = None;
                        self.tell_feedback(json!({ "t": "sent", "queued": queued }));
                    }
                    Sent::Failed(why) => {
                        trace::note(&format!("feedback\tfailed\t{why}"));
                        self.tell_feedback(json!({ "t": "failed", "why": why }));
                    }
                }
            }
        }
        self.boot_pages_showing("feedback");
    }

    /// What the page of the corner asked for.
    pub(super) fn feedback_page(&mut self, id: TabId, kind: &str, message: &Value) {
        let text = |name: &str| message.get(name).and_then(Value::as_str);
        match kind {
            // The page is drawn, its caret in the box for the words: what
            // is typed now goes there (unless the address bar was taken
            // meanwhile, or another tab is in front).
            "feedback.ready" => {
                if self.tabs.active() == Some(id) && self.ui.as_ref().is_some_and(|ui| !ui.shell.address_focused()) {
                    self.give_keyboard();
                }
                return;
            }
            // A file the person picked, dropped or pasted, as base64 (with
            // or without its data: start).
            "feedback.add" => {
                let Some(data) = text("data") else { return };
                let data = data.split_once(";base64,").map_or(data, |(_, rest)| rest);
                if data.len() > feedback::MOST_SOURCE / 3 * 4 + 4 {
                    self.tell_feedback(json!({ "t": "refused", "why": "too_big" }));
                    return;
                }
                if self.corner.pictures.len() + self.corner.making >= feedback::MOST_PICTURES {
                    self.tell_feedback(json!({ "t": "refused", "why": "full" }));
                    return;
                }
                let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else {
                    self.tell_feedback(json!({ "t": "refused", "why": "unreadable" }));
                    return;
                };
                self.corner.making += 1;
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let _ = proxy.send_event(UserEvent::Feedback(Box::new(News::Added(feedback::fit(&bytes)))));
                });
            }
            // The picture of the page that was in front.
            "feedback.shot" => {
                if self.corner.pictures.len() + self.corner.making >= feedback::MOST_PICTURES {
                    self.tell_feedback(json!({ "t": "refused", "why": "full" }));
                    return;
                }
                if let Some((picture, _)) = self.corner.shot.take() {
                    trace::note(&format!("feedback\tadded\t{}\t{}", picture.mime, picture.bytes.len()));
                    self.corner.next += 1;
                    self.corner.pictures.push((self.corner.next, picture));
                }
            }
            "feedback.shot.skip" => self.corner.shot = None,
            "feedback.remove" => {
                let id = message.get("id").and_then(Value::as_u64).unwrap_or(0);
                self.corner.pictures.retain(|(n, _)| u64::from(*n) != id);
            }
            "feedback.send" => {
                if self.corner.sending {
                    return;
                }
                let words = text("message").unwrap_or("").trim().to_string();
                if words.is_empty() && self.corner.pictures.is_empty() {
                    return;
                }
                let contact = text("contact").unwrap_or("").to_string();
                let system = message.get("system").and_then(Value::as_bool).unwrap_or(false).then(|| self.feedback_system());
                let pictures: Vec<&Picture> = self.corner.pictures.iter().map(|(_, p)| p).collect();
                let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
                let (content_type, body) = feedback::form(&feedback::Feedback { message: &words, contact: &contact, system: system.as_ref(), pictures: &pictures }, seed);
                // The size, the pictures and whether the line about the
                // computer went: never the words.
                trace::note(&format!("feedback\tsending\t{}\t{}\t{}", pictures.len(), body.len(), if system.is_some() { "system" } else { "-" }));
                self.corner.sending = true;
                let to = self.args.feedback_to.clone().unwrap_or_else(|| feedback::RELAY.to_string());
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let sent = feedback::send(&to, &content_type, body);
                    let _ = proxy.send_event(UserEvent::Feedback(Box::new(News::Sent(sent))));
                });
            }
            _ => return,
        }
        self.boot_pages_showing("feedback");
    }

    fn feedback_system(&self) -> System {
        System::here(self.ui.as_ref().and_then(|ui| ui.host.engine_version()), self.i18n.lang())
    }

    /// What the page of the corner shows.
    pub(super) fn feedback_view(&self) -> Value {
        let pictures: Vec<Value> = self.corner.pictures.iter().map(|(id, p)| json!({ "id": id, "thumb": p.thumb, "w": p.width, "h": p.height, "kb": p.bytes.len().div_ceil(1024) })).collect();
        let shot = self.corner.shot.as_ref().map(|(p, site)| json!({ "thumb": p.thumb, "site": site }));
        json!({
            "pictures": pictures,
            "shot": shot,
            "making": self.corner.making,
            "sending": self.corner.sending,
            "system": self.feedback_system().line(),
            "most": { "text": feedback::MOST_TEXT, "contact": feedback::MOST_CONTACT, "pictures": feedback::MOST_PICTURES },
        })
    }

    /// A word to the page of the corner, wherever it is open.
    fn tell_feedback(&self, said: Value) {
        let Some(ui) = &self.ui else { return };
        for id in ui.host.ids() {
            if ui.host.url(id).is_some_and(|u| omnibox::internal_page(&u) == Some("feedback")) {
                ui.host.eval(id, &format!("if (location.protocol === 'skanpro:' && window.__skanproFeedback) window.__skanproFeedback({said});"));
            }
        }
    }

    fn boot_pages_showing(&self, page: &str) {
        let Some(ui) = &self.ui else { return };
        for id in ui.host.ids() {
            if ui.host.url(id).is_some_and(|u| omnibox::internal_page(&u) == Some(page)) {
                self.boot_page(id);
            }
        }
    }

    /// A tab went: once no page of the corner is left, what it held goes
    /// too (unless it is on its way).
    pub(super) fn feedback_tab_gone(&mut self) {
        let open = self.tabs.tabs().iter().any(|tab| omnibox::internal_page(&tab.url) == Some("feedback"));
        if !open && !self.corner.sending {
            self.corner = Corner::default();
        }
    }
}
