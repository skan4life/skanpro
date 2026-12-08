//! Asks the search engine what people search for, for the rows under the
//! address bar (`skanpro_core::suggest` decides what may be asked and what
//! is shown).
//!
//! One thread, started the first time the user types, does the asking: the
//! main thread never waits for the network. Keystrokes come faster than
//! answers, so the thread only ever asks about the latest text, after a
//! short pause, and an answer for text that is no longer in the address
//! bar is dropped by the app.

use crate::UserEvent;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use winit::event_loop::EventLoopProxy;

/// How long typing must pause before the engine is asked: one request per
/// burst of typing rather than one per key.
const SETTLE: Duration = Duration::from_millis(90);

pub struct Asker {
    to_thread: Option<Sender<(String, String)>>,
    proxy: EventLoopProxy<UserEvent>,
}

impl Asker {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self { to_thread: None, proxy }
    }

    /// Ask `url` (the engine's suggestion address for `typed`). The answer
    /// comes back as `UserEvent::Suggestions(typed, list)`.
    pub fn ask(&mut self, typed: &str, url: String) {
        if self.to_thread.is_none() {
            let (tx, rx) = channel();
            let proxy = self.proxy.clone();
            if std::thread::Builder::new().name("suggest".into()).spawn(move || run(rx, proxy)).is_err() {
                return;
            }
            self.to_thread = Some(tx);
        }
        if let Some(tx) = &self.to_thread {
            let _ = tx.send((typed.to_string(), url));
        }
    }
}

fn run(rx: Receiver<(String, String)>, proxy: EventLoopProxy<UserEvent>) {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .tls_config(tls)
        .user_agent("SKANPro")
        .http_status_as_error(true)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    while let Ok(mut latest) = rx.recv() {
        // Let the typing settle; keep only the last thing typed.
        loop {
            match rx.recv_timeout(SETTLE) {
                Ok(newer) => latest = newer,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let (typed, url) = latest;
        let list = match agent.get(&url).call() {
            Ok(mut answer) => answer.body_mut().with_config().limit(64 * 1024).read_to_string().map(|body| skanpro_core::suggest::parse_answer(&body)).unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        if proxy.send_event(UserEvent::Suggestions(typed, list)).is_err() {
            return;
        }
    }
}
