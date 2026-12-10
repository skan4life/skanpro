//! Video downloads in the window (D-120): which tabs show a video, the top
//! bar's video button and its panel of qualities, the button on the video
//! itself (page.js), and the downloads that come of them, which join the
//! downloads list like the engine's.

use super::downloads::human_bytes;
use super::*;
use crate::download::{Action, News as DownloadNews};
use crate::video::{self, find, job, News as VideoNews};
use skanpro_media::offer::Offer;
use skanpro_media::Seen;
use skanpro_ui::{VideoInfo, VideoPart, VideoRow, VideoState, VideoWhy};
use std::path::PathBuf;

/// What a tab's page showed of its video.
#[derive(Default)]
pub(super) struct TabVideo {
    /// Addresses the browser saw it fetch, oldest first.
    sightings: Vec<find::Sighting>,
    /// It plays a video that may be downloaded.
    shown: bool,
}

/// One look at a page for its video, from the press to the qualities.
pub(super) struct Look {
    number: u64,
    tab: TabId,
    scan: Option<find::Scan>,
    candidates: Vec<find::Candidate>,
    offers: Vec<Offer>,
}

/// A quality picked, waiting for its cookies and, where the person asked
/// to be asked, for where it goes.
pub(super) struct Picked {
    number: u64,
    offer: Offer,
    scan: find::Scan,
    cookies: Option<Vec<(String, String)>>,
}

/// Addresses the browser keeps for a tab's page at most.
const MAX_SIGHTINGS: usize = 64;

impl App {
    /// The browser saw the page fetch a video's playlist, manifest or file.
    pub(super) fn video_seen(&mut self, id: TabId, url: String, seen: Seen) {
        let tab = self.tab_videos.entry(id).or_default();
        if tab.sightings.len() >= MAX_SIGHTINGS {
            tab.sightings.remove(0);
        }
        tab.sightings.push(find::Sighting { url, seen });
        let first = seen != Seen::YouTube && !tab.shown;
        if first {
            tab.shown = true;
        }
        if trace::on() {
            trace::note(&format!("video-seen\t{}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64), seen_word(seen)));
        }
        if first {
            self.sync();
        }
    }

    /// The page said it plays a video (page.js). A hint: it only shows the
    /// button.
    pub(super) fn video_told(&mut self, id: TabId) {
        let tab = self.tab_videos.entry(id).or_default();
        if !tab.shown {
            tab.shown = true;
            trace::note(&format!("video-seen\t{}\tpage", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
            self.sync();
        }
    }

    /// A new page in the tab: what the page left showed of its video, for
    /// when it comes back whole (D-096).
    pub(super) fn video_page_left(&mut self, id: TabId) -> Option<TabVideo> {
        self.tab_videos.remove(&id)
    }

    /// The page left came back whole from the engine's back/forward cache
    /// (D-096): it fetches nothing again and says nothing again, so what it
    /// showed of its video when it was left is the tab's again, before
    /// anything seen since it came back.
    pub(super) fn video_page_back(&mut self, id: TabId, before: TabVideo) {
        let since = self.tab_videos.remove(&id).unwrap_or_default();
        let mut sightings = before.sightings;
        sightings.extend(since.sightings);
        let over = sightings.len().saturating_sub(MAX_SIGHTINGS);
        sightings.drain(..over);
        self.tab_videos.insert(id, TabVideo { sightings, shown: before.shown || since.shown });
    }

    /// A new page in the tab: what the last one showed goes.
    pub(super) fn video_page_gone(&mut self, id: TabId) {
        self.tab_videos.remove(&id);
        if self.video_look.as_ref().is_some_and(|look| look.tab == id) {
            self.video_look = None;
            if self.ui.as_ref().is_some_and(|ui| ui.shell.video_open()) {
                self.close_panel();
            }
        }
    }

    /// The video button shows for the tab in front.
    pub(super) fn video_button_wanted(&self) -> bool {
        let Some(tab) = self.tabs.active_tab() else { return false };
        // Its panel open for this page keeps it (asked for from a menu).
        let open = self.ui.as_ref().is_some_and(|ui| ui.shell.video_open()) && self.video_look.as_ref().is_some_and(|look| look.tab == tab.id);
        open || (is_web(&tab.url) && self.tab_videos.get(&tab.id).is_some_and(|t| t.shown) && !find::on_youtube(&tab.url))
    }

    /// The panel belongs to the page it looked at: another tab in front
    /// closes it.
    pub(super) fn video_follow_tab(&mut self) {
        let front = self.tabs.active();
        let open = self.ui.as_ref().is_some_and(|ui| ui.shell.video_open());
        if open && self.video_look.as_ref().is_some_and(|look| Some(look.tab) != front) {
            self.close_panel();
        }
    }

    /// What the page script needs to know of the button on videos. None
    /// where the window has no panels over the page yet (macOS, Linux).
    pub(super) fn video_labels(&self, panels: bool) -> Value {
        if !panels {
            return json!({});
        }
        json!({ "video": self.i18n.t("video.title"), "video_on": self.settings.downloads.video_button, "youtube": false })
    }

    /// The setting for the button on videos changed: the open pages hear.
    pub(super) fn video_button_setting(&self) {
        let Some(ui) = &self.ui else { return };
        let js = format!("window.__skanproVideoButton && window.__skanproVideoButton({});", self.settings.downloads.video_button);
        for tab in self.tabs.tabs().iter().filter(|t| is_web(&t.url)) {
            ui.host.eval(tab.id, &js);
        }
    }

    /// The top bar's video button, the button on a video, or the page's
    /// menu: look at the page in front for its video, with the panel open
    /// meanwhile.
    pub(super) fn video_button(&mut self) {
        let Some(tab) = self.tabs.active_tab() else { return };
        if !is_web(&tab.url) {
            return;
        }
        let (id, title) = (tab.id, tab.title.clone());
        self.video_number += 1;
        let number = self.video_number;
        self.video_look = Some(Look { number, tab: id, scan: None, candidates: Vec::new(), offers: Vec::new() });
        trace::note(&format!("video-look\t{number}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
        self.tab_videos.entry(id).or_default().shown = true;
        self.sync();
        // YouTube's own pages: nothing is looked for (D-121).
        let youtube = find::on_youtube(&self.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default());
        let state = if youtube { self.video_message(VideoWhy::YouTube) } else { VideoState::Looking };
        let info = self.video_info(&title, state);
        let Some(ui) = &mut self.ui else { return };
        ui.shell.set_video_button(true);
        if !ui.shell.open_video(info) {
            // No panels over the page on this system yet.
            trace::note("video-panel\tcannot-open");
            return;
        }
        if youtube {
            trace::note(&format!("video-found\t{number}\tyoutube\t[]"));
            self.paint(false);
            return;
        }
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        ui.host.look_in_page(
            id,
            video::GRAB_SCRIPT,
            Box::new(move |json| {
                let _ = proxy.send_event(UserEvent::Video(VideoNews::Scanned { tab: id, number, json }));
            }),
        );
        self.paint(false);
    }

    pub(super) fn on_video(&mut self, news: VideoNews) {
        match news {
            VideoNews::Scanned { tab, number, json } => self.video_scanned(tab, number, json),
            VideoNews::Cookies { number, pick: None, cookies } => {
                let Some(look) = self.video_look.as_mut().filter(|l| l.number == number) else { return };
                let Some(scan) = look.scan.clone() else { return };
                trace::note(&format!("video-cookies\t{number}\t{}", cookies.len()));
                video::resolve(look.tab, number, scan, look.candidates.clone(), cookies, &self.proxy);
            }
            VideoNews::Cookies { number, pick: Some(_), cookies } => {
                let Some(picked) = self.video_picked.as_mut().filter(|p| p.number == number) else { return };
                picked.cookies = Some(cookies);
                self.video_place();
            }
            VideoNews::Placed { number, path } => self.video_placed(number, path),
            VideoNews::Found { tab, number, outcome } => self.video_found(tab, number, outcome),
            VideoNews::Job { key, report } => {
                if let job::Report::Failed(why) = &report {
                    trace::note(&format!("video-failed\t{why}"));
                }
                self.video.heard(key, &report);
                self.on_download(video::download_news(key, report));
            }
        }
    }

    /// The page script's answer: the addresses worth a look, and the
    /// engine's cookies for them.
    fn video_scanned(&mut self, tab: TabId, number: u64, json: Option<String>) {
        let Some(look) = self.video_look.as_mut().filter(|l| l.number == number && l.tab == tab) else { return };
        let mut scan = json.as_deref().and_then(find::Scan::parse).unwrap_or_default();
        // The page's own say of where it is counts for nothing: the tab's
        // address does.
        let page = self.tabs.get(tab).map(|t| t.url.clone()).unwrap_or_default();
        scan.page = page;
        let sightings = self.tab_videos.get(&tab).map(|t| t.sightings.clone()).unwrap_or_default();
        let candidates = find::candidates(&scan, &sightings);
        if trace::on() {
            trace::note(&format!("video-scanned\t{number}\t{}\t{}\t{}\t{}", json.is_some(), scan.videos.len(), scan.urls.len(), candidates.len()));
        }
        let addresses = video::cookie_addresses(std::iter::once(scan.page.as_str()).chain(candidates.iter().map(|c| c.url.as_str())), 8);
        look.scan = Some(scan);
        look.candidates = candidates;
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        ui.host.cookies(
            tab,
            addresses,
            Box::new(move |cookies| {
                let _ = proxy.send_event(UserEvent::Video(VideoNews::Cookies { number, pick: None, cookies }));
            }),
        );
    }

    fn video_found(&mut self, tab: TabId, number: u64, outcome: find::Outcome) {
        let Some(look) = self.video_look.as_mut().filter(|l| l.number == number && l.tab == tab) else { return };
        let title = look.scan.as_ref().map(|s| s.title.clone()).unwrap_or_default();
        let (state, word) = match outcome {
            find::Outcome::Offers(offers) => {
                look.offers = offers;
                (VideoState::Offers(self.video_rows()), "offers")
            }
            find::Outcome::Protected => (self.video_message(VideoWhy::Protected), "protected"),
            find::Outcome::Live => (self.video_message(VideoWhy::Live), "live"),
            find::Outcome::YouTube => (self.video_message(VideoWhy::YouTube), "youtube"),
            find::Outcome::Nothing => (self.video_message(VideoWhy::Nothing), "nothing"),
        };
        if trace::on() {
            let rows: Vec<Value> = self.video_look.as_ref().map_or(&[][..], |l| &l.offers[..]).iter().map(|o| json!([o.width, o.height, o.fps, o.codec, o.bytes, o.audio_only(), o.whole()])).collect();
            trace::note(&format!("video-found\t{number}\t{word}\t{}", Value::Array(rows)));
        }
        let info = self.video_info(&title, state);
        if let Some(ui) = &mut self.ui {
            ui.shell.update_video(info);
            if trace::on() && ui.shell.video_open() {
                let parts: serde_json::Map<String, Value> = ui.shell.panel_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
                trace::note(&format!("video-panel\t{}", Value::Object(parts)));
            }
        }
        self.paint(false);
    }

    /// A quality was pressed: it downloads, once the engine's cookies for
    /// its addresses are there.
    pub(super) fn video_part(&mut self, part: VideoPart) {
        let VideoPart::Pick(i) = part;
        let Some(look) = &self.video_look else { return };
        let (Some(offer), Some(scan)) = (look.offers.get(i).cloned(), look.scan.clone()) else { return };
        let (tab, number) = (look.tab, look.number);
        trace::note(&format!("video-picked\t{i}\t{}", offer.height));
        self.close_panel();
        let addresses = video::cookie_addresses(std::iter::once(scan.page.as_str()).chain(offer.urls()), 8);
        self.video_picked = Some(Picked { number, offer, scan, cookies: None });
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        ui.host.cookies(
            tab,
            addresses,
            Box::new(move |cookies| {
                let _ = proxy.send_event(UserEvent::Video(VideoNews::Cookies { number, pick: Some(i), cookies }));
            }),
        );
    }

    /// Where the picked video goes: the downloads folder, or where the
    /// person says, if they asked to be asked.
    fn video_place(&mut self) {
        let Some(picked) = &self.video_picked else { return };
        let name = video::file_name(&picked.scan.title, &self.quality_label(&picked.offer), "video");
        let rule = self.download_rule();
        if !rule.ask {
            let number = picked.number;
            self.video_placed(number, Some(rule.folder().join(format!("{name}.{}", picked.offer.ending))));
            return;
        }
        let Some(ui) = &self.ui else { return };
        let (proxy, number) = (self.proxy.clone(), picked.number);
        platform::save_as(
            &ui.window,
            &rule.target(std::path::Path::new(&format!("{name}.{}", picked.offer.ending))),
            Box::new(move |path| {
                let _ = proxy.send_event(UserEvent::Video(VideoNews::Placed { number, path }));
            }),
        );
    }

    /// Start the download, into `path` (its ending is the video's own).
    fn video_placed(&mut self, number: u64, path: Option<PathBuf>) {
        let Some(picked) = self.video_picked.take_if(|p| p.number == number) else { return };
        let Some(path) = path else {
            trace::note("video-declined");
            return;
        };
        let folder = path.parent().map(PathBuf::from).unwrap_or_else(|| self.download_rule().folder());
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "video".into());
        let total = picked.offer.bytes;
        let ending = picked.offer.ending;
        let client = video::fetch::Client::new(video::fetch::Headers {
            user_agent: picked.scan.ua.clone(),
            referer: picked.scan.page.clone(),
            cookies: picked.cookies.unwrap_or_default(),
        });
        let page = picked.scan.page.clone();
        let plan = job::Plan { offer: picked.offer, folder: folder.clone(), name: name.clone(), client };
        let key = self.video.start(plan, &self.proxy);
        trace::note(&format!("video-started\t{total}\t{ending}"));
        self.on_download(DownloadNews::Started { key, url: page, path: folder.join(format!("{name}.{ending}")), total });
        if let Some(&id) = self.download_keys.get(&key) {
            self.downloads.set_video(id);
        }
    }

    /// A button of the downloads list for a video download of ours. False:
    /// not ours.
    pub(super) fn video_action(&mut self, key: u64, action: Action) -> bool {
        if !video::is_ours(key) {
            return false;
        }
        let worked = self.video.act(key, action, &self.proxy);
        trace::note(&format!("download-action\t{action:?}\t{}", if worked { "done" } else { "refused" }));
        true
    }

    /// Try a video download again whose download is gone (SKANPro was
    /// closed meanwhile): its page opens in front, where the button finds
    /// it again. What it had fetched is kept and used.
    pub(super) fn video_again(&mut self, id: u64) -> bool {
        let Some(d) = self.downloads.get(id).filter(|d| d.video) else { return false };
        let url = d.url.clone();
        if is_web(&url) {
            self.downloads.remove(id);
            self.touch();
            self.close_panel();
            let tab = self.tabs.open(&url, "", Placement::End, true);
            self.ensure_view(tab);
            self.sync();
            self.downloads_changed(false, true);
        }
        true
    }

    /// The list forgot a download: a video download of ours stops, and what
    /// it left behind goes.
    pub(super) fn video_forget(&mut self, key: u64) {
        if video::is_ours(key) {
            self.video.forget(key);
        }
    }

    fn video_info(&self, title: &str, state: VideoState) -> VideoInfo {
        let t = &self.i18n;
        VideoInfo {
            title: t.t("video.title").to_string(),
            subtitle: title.to_string(),
            state,
            looking: t.t("video.looking").to_string(),
            best_mark: t.t("video.best").to_string(),
        }
    }

    fn video_message(&self, why: VideoWhy) -> VideoState {
        let key = match why {
            VideoWhy::Protected => "protected",
            VideoWhy::Live => "live",
            VideoWhy::Nothing => "nothing",
            VideoWhy::YouTube => "youtube",
        };
        VideoState::Message { why, headline: self.i18n.t(&format!("video.{key}.title")).to_string(), detail: self.i18n.t(&format!("video.{key}.text")).to_string() }
    }

    /// The qualities found, as the panel words them.
    fn video_rows(&self) -> Vec<VideoRow> {
        let Some(look) = &self.video_look else { return Vec::new() };
        let t = &self.i18n;
        let best = look.offers.iter().position(|o| !o.audio_only());
        look.offers
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let mut detail: Vec<String> = Vec::new();
                if let Some(fps) = o.fps.filter(|f| *f > 0.0) {
                    detail.push(t.tf("video.fps", &[("n", &format!("{}", fps.round() as u32))]));
                }
                if o.hdr {
                    detail.push("HDR".into());
                }
                let codec = if o.audio_only() { audio_codec(o) } else { o.codec };
                if !codec.is_empty() {
                    detail.push(codec.to_string());
                } else if o.whole() {
                    detail.push(o.ending.to_uppercase());
                }
                if o.bytes > 0 {
                    detail.push(t.tf("video.about", &[("size", &human_bytes(o.bytes, t.lang()))]));
                }
                VideoRow { label: self.quality_label(o), badge: badge(o).to_string(), detail: detail.join(" · "), best: Some(i) == best && o.height > 0, sound: o.audio_only() }
            })
            .collect()
    }

    /// "1080p", "1080p60", "Chỉ tiếng", "Video MP4".
    fn quality_label(&self, o: &Offer) -> String {
        if o.audio_only() {
            return self.i18n.t("video.sound").to_string();
        }
        let short = short_side(o);
        if short == 0 {
            return self.i18n.tf("video.file", &[("kind", &o.ending.to_uppercase())]);
        }
        match o.fps.map(|f| f.round() as u32).filter(|f| *f >= 48) {
            Some(fps) => format!("{short}p{fps}"),
            None => format!("{short}p"),
        }
    }
}

/// The picture's short side: what "1080p" counts, upright or not.
fn short_side(o: &Offer) -> u32 {
    if o.width > 0 && o.height > 0 {
        o.width.min(o.height)
    } else {
        o.height
    }
}

/// "4K", "2K", "Full HD", "HD", or nothing.
fn badge(o: &Offer) -> &'static str {
    match short_side(o) {
        0 => "",
        s if s >= 2000 => "4K",
        s if s >= 1400 => "2K",
        s if s >= 1000 => "Full HD",
        s if s >= 700 => "HD",
        _ => "",
    }
}

/// The sound's kind, by its common name.
fn audio_codec(o: &Offer) -> &'static str {
    let codecs = o.audio.as_ref().or(o.video.as_ref()).map_or("", |t| t.codecs.as_str()).to_ascii_lowercase();
    if codecs.contains("mp4a") {
        "AAC"
    } else if codecs.contains("opus") {
        "Opus"
    } else if codecs.contains("ec-3") {
        "Dolby Digital Plus"
    } else if codecs.contains("ac-3") {
        "Dolby Digital"
    } else if codecs.contains("flac") {
        "FLAC"
    } else {
        ""
    }
}

fn seen_word(seen: Seen) -> &'static str {
    match seen {
        Seen::Hls => "hls",
        Seen::Dash => "dash",
        Seen::File(_) => "file",
        Seen::YouTube => "youtube",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(width: u32, height: u32) -> Offer {
        let track = skanpro_media::Track { init: None, parts: Vec::new(), wrapping: skanpro_media::Wrapping::Fmp4, codecs: "avc1.640028".into(), bandwidth: 0 };
        Offer {
            width,
            height,
            fps: None,
            hdr: false,
            codec: "H.264",
            bandwidth: 0,
            seconds: 0.0,
            bytes: 0,
            video: Some(track),
            audio: None,
            video_shift: 0.0,
            audio_shift: 0.0,
            ending: "mp4",
        }
    }

    #[test]
    fn badges_go_by_the_short_side() {
        assert_eq!(badge(&offer(3840, 2160)), "4K");
        assert_eq!(badge(&offer(2160, 3840)), "4K", "upright 4K is 4K too");
        assert_eq!(badge(&offer(2560, 1440)), "2K");
        assert_eq!(badge(&offer(1920, 1080)), "Full HD");
        assert_eq!(badge(&offer(1080, 1920)), "Full HD");
        assert_eq!(badge(&offer(1280, 720)), "HD");
        assert_eq!(badge(&offer(854, 480)), "");
        assert_eq!(badge(&offer(0, 0)), "");
    }

    #[test]
    fn sound_has_its_common_name() {
        let mut o = offer(0, 0);
        o.video = None;
        o.audio = Some(skanpro_media::Track { init: None, parts: Vec::new(), wrapping: skanpro_media::Wrapping::Fmp4, codecs: "mp4a.40.2".into(), bandwidth: 0 });
        assert_eq!(audio_codec(&o), "AAC");
        o.audio.as_mut().unwrap().codecs = "opus".into();
        assert_eq!(audio_codec(&o), "Opus");
    }
}
