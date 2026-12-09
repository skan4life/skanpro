//! YouTube's dislike counts, from the Return YouTube Dislike service (the
//! owner asked for them back; the setting `youtube_dislikes` turns this
//! off). The page script names the video (`assets/scripts/page.js`); one
//! thread asks the service, so the main thread never waits; the answer goes
//! back to the page as a number.

use crate::UserEvent;
use skanpro_core::TabId;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use winit::event_loop::EventLoopProxy;

/// Numbers kept, so that going back to a video does not ask again.
const KEPT: usize = 200;

/// A YouTube video id: eleven of `A-Z a-z 0-9 - _`. Anything else that a
/// page says is not passed on.
pub fn is_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The dislikes in the service's answer, `{"id": ..., "dislikes": n, ...}`.
pub fn parse(body: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(body).ok()?.get("dislikes")?.as_u64()
}

pub struct Dislikes {
    to_thread: Option<Sender<(TabId, String)>>,
    proxy: EventLoopProxy<UserEvent>,
    known: HashMap<String, u64>,
}

impl Dislikes {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self { to_thread: None, proxy, known: HashMap::new() }
    }

    /// The number for `id`, if it is known already; otherwise it is asked
    /// for and arrives as `UserEvent::Dislikes`.
    pub fn get(&mut self, tab: TabId, id: &str) -> Option<u64> {
        if let Some(n) = self.known.get(id) {
            return Some(*n);
        }
        // A thread that ended (it panicked) takes no more questions: a new
        // one is started and asked again, instead of every later video going
        // without a number (D-141).
        for _ in 0..2 {
            if self.to_thread.is_none() {
                self.to_thread = self.start();
            }
            let Some(tx) = &self.to_thread else { return None };
            if tx.send((tab, id.to_string())).is_ok() {
                break;
            }
            self.to_thread = None;
        }
        None
    }

    /// The thread that asks the service, one question after the other.
    fn start(&self) -> Option<Sender<(TabId, String)>> {
        let (tx, rx) = channel::<(TabId, String)>();
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("dislikes".into()).spawn(move || {
            let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
            let config = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(8)))
                .tls_config(tls)
                .user_agent("SKANPro")
                .http_status_as_error(true)
                .build();
            let agent = ureq::Agent::new_with_config(config);
            while let Ok((tab, id)) = rx.recv() {
                let url = format!("https://returnyoutubedislikeapi.com/votes?videoId={id}");
                let said = match agent.get(&url).call() {
                    Ok(mut answer) => match answer.body_mut().with_config().limit(16 * 1024).read_to_string().ok().and_then(|body| parse(&body)) {
                        Some(n) => UserEvent::Dislikes(tab, id, n),
                        None => UserEvent::DislikesFailed("an answer without a count".into()),
                    },
                    // Why, without the address (it names the video).
                    Err(ureq::Error::StatusCode(code)) => UserEvent::DislikesFailed(format!("status {code}")),
                    Err(ureq::Error::Timeout(_)) => UserEvent::DislikesFailed("no answer in time".into()),
                    Err(e) => UserEvent::DislikesFailed(format!("{e}").replace(&url, "<address>").chars().take(120).collect()),
                };
                if proxy.send_event(said).is_err() {
                    return;
                }
            }
        });
        spawned.ok().map(|_| tx)
    }

    pub fn keep(&mut self, id: &str, n: u64) {
        if self.known.len() >= KEPT {
            self.known.clear();
        }
        self.known.insert(id.to_string(), n);
    }
}

/// What to run in the page to show the number.
pub fn script(id: &str, n: u64) -> String {
    format!("window.__skanproDislikes && window.__skanproDislikes({}, {n});", serde_json::to_string(id).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_video_ids_pass() {
        assert!(is_video_id("dQw4w9WgXcQ"));
        assert!(is_video_id("a-b_c-d_e-f"));
        assert!(!is_video_id("dQw4w9WgXc"));
        assert!(!is_video_id("dQw4w9WgXcQQ"));
        assert!(!is_video_id("dQw4w9W\"XcQ"));
        assert!(!is_video_id("dQw4w9W/XcQ"));
    }

    #[test]
    fn answers_are_read() {
        assert_eq!(parse(r#"{"id":"dQw4w9WgXcQ","likes":10,"dislikes":4321,"rating":4.9}"#), Some(4321));
        assert_eq!(parse(r#"{"dislikes":-1}"#), None);
        assert_eq!(parse("<html>"), None);
        assert_eq!(parse("{}"), None);
    }

    #[test]
    fn the_script_carries_only_the_id_and_a_number() {
        assert_eq!(script("dQw4w9WgXcQ", 12), r#"window.__skanproDislikes && window.__skanproDislikes("dQw4w9WgXcQ", 12);"#);
    }
}
