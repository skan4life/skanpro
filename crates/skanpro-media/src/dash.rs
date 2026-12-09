//! DASH manifests (ISO/IEC 23009-1, MPD): periods hold adaptation sets
//! (one per kind of track), which hold representations (one per
//! quality). A representation's pieces are named by a template, listed,
//! or are one whole file.

use crate::{Part, Track, Wrapping};
use roxmltree::{Document, Node};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Representation {
    pub id: String,
    pub kind: Kind,
    pub bandwidth: u64,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f32>,
    pub codecs: String,
    /// `video/mp4`, `audio/webm`...
    pub mime: String,
    pub language: Option<String>,
    /// The set's role is the main one (or names none).
    pub main: bool,
    pub protected: bool,
    pub hdr: bool,
    pub track: Track,
    /// `presentationTimeOffset`, in seconds.
    pub shift: f64,
}

impl Representation {
    /// Its pieces are MP4 (which SKANPro joins), not WebM.
    pub fn is_mp4(&self) -> bool {
        !self.mime.contains("webm") && !self.codecs.starts_with("vp8") && !self.codecs.starts_with("vorbis")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub live: bool,
    pub seconds: f64,
    pub representations: Vec<Representation>,
}

/// ISO 8601 durations as DASH writes them: `PT1H2M3.5S`, `P1DT2H`.
pub fn duration(text: &str) -> Option<f64> {
    let t = text.trim();
    let rest = t.strip_prefix('P')?;
    let (date, time) = rest.split_once('T').unwrap_or((rest, ""));
    let mut total = 0.0;
    let mut number = String::new();
    for c in date.chars() {
        match c {
            'Y' => total += number.parse::<f64>().ok()? * 365.0 * 86400.0,
            'M' => total += number.parse::<f64>().ok()? * 30.0 * 86400.0,
            'W' => total += number.parse::<f64>().ok()? * 7.0 * 86400.0,
            'D' => total += number.parse::<f64>().ok()? * 86400.0,
            _ => {
                number.push(c);
                continue;
            }
        }
        number.clear();
    }
    for c in time.chars() {
        match c {
            'H' => total += number.parse::<f64>().ok()? * 3600.0,
            'M' => total += number.parse::<f64>().ok()? * 60.0,
            'S' => total += number.parse::<f64>().ok()?,
            _ => {
                number.push(c);
                continue;
            }
        }
        number.clear();
    }
    Some(total)
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a, 'i: 'a>(node: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children().filter(move |c| c.is_element() && c.tag_name().name() == name)
}

/// The base address at a level: its first `BaseURL` against the one above.
fn base_at(node: Node, above: &Url) -> Url {
    match child(node, "BaseURL").and_then(|b| b.text()).map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => above.join(text).unwrap_or_else(|_| above.clone()),
        None => above.clone(),
    }
}

/// The segment template as the levels give it, the lower overriding.
#[derive(Clone, Debug, Default)]
struct Template {
    media: Option<String>,
    initialization: Option<String>,
    timescale: Option<u64>,
    duration: Option<u64>,
    start_number: Option<u64>,
    pto: Option<u64>,
    /// (t, d, r)
    timeline: Option<Vec<(Option<u64>, u64, i64)>>,
    init_child: Option<(String, Option<(u64, u64)>)>,
}

fn range(text: &str) -> Option<(u64, u64)> {
    let (a, b) = text.trim().split_once('-')?;
    let (a, b): (u64, u64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (b >= a).then_some((a, b - a + 1))
}

impl Template {
    fn over(mut self, node: Node) -> Self {
        let attr = |n: &str| node.attribute(n).map(str::to_string);
        let num = |n: &str| node.attribute(n).and_then(|v| v.trim().parse::<u64>().ok());
        if let Some(v) = attr("media") {
            self.media = Some(v);
        }
        if let Some(v) = attr("initialization") {
            self.initialization = Some(v);
        }
        self.timescale = num("timescale").or(self.timescale);
        self.duration = num("duration").or(self.duration);
        self.start_number = num("startNumber").or(self.start_number);
        self.pto = num("presentationTimeOffset").or(self.pto);
        if let Some(tl) = child(node, "SegmentTimeline") {
            self.timeline = Some(
                children(tl, "S")
                    .map(|s| {
                        let t = s.attribute("t").and_then(|v| v.parse().ok());
                        let d = s.attribute("d").and_then(|v| v.parse().ok()).unwrap_or(0);
                        let r = s.attribute("r").and_then(|v| v.parse().ok()).unwrap_or(0);
                        (t, d, r)
                    })
                    .collect(),
            );
        }
        if let Some(init) = child(node, "Initialization") {
            if let Some(src) = init.attribute("sourceURL") {
                self.init_child = Some((src.to_string(), init.attribute("range").and_then(range)));
            }
        }
        self
    }
}

/// `$RepresentationID$`, `$Number%05d$`, `$Time$`, `$Bandwidth$`, `$$`.
fn fill(template: &str, id: &str, bandwidth: u64, number: u64, time: u64) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('$') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &after[..end];
        rest = &after[end + 1..];
        if token.is_empty() {
            out.push('$');
            continue;
        }
        let (name, format) = token.split_once('%').unwrap_or((token, ""));
        let value = match name {
            "RepresentationID" => {
                out.push_str(id);
                continue;
            }
            "Number" => number,
            "Time" => time,
            "Bandwidth" => bandwidth,
            _ => {
                out.push('$');
                out.push_str(token);
                out.push('$');
                continue;
            }
        };
        let width: usize = format.trim_start_matches('0').trim_end_matches(['d', 'i', 'u']).parse().unwrap_or(0);
        out.push_str(&format!("{value:0width$}"));
    }
    out.push_str(rest);
    out
}

/// A period's length: its own, or up to the next one, or to the end.
fn period_seconds(period: Node, next_start: Option<f64>, total: Option<f64>) -> Option<f64> {
    if let Some(d) = period.attribute("duration").and_then(duration) {
        return Some(d);
    }
    let start = period.attribute("start").and_then(duration).unwrap_or(0.0);
    next_start.or(total).map(|end| (end - start).max(0.0))
}

/// Read a manifest that came from `base`.
pub fn parse(text: &str, base: &Url) -> Result<Manifest, String> {
    let doc = Document::parse(text).map_err(|e| e.to_string())?;
    let mpd = doc.root_element();
    if mpd.tag_name().name() != "MPD" {
        return Err("not an MPD".into());
    }
    let live = mpd.attribute("type") == Some("dynamic");
    let total = mpd.attribute("mediaPresentationDuration").and_then(duration);
    let mpd_base = base_at(mpd, base);
    let periods: Vec<Node> = children(mpd, "Period").collect();
    // The longest period is the programme; shorter ones before or after
    // it are advertisements or bumpers.
    let mut best: Option<(Node, f64)> = None;
    for (i, p) in periods.iter().enumerate() {
        let next = periods.get(i + 1).and_then(|n| n.attribute("start")).and_then(duration);
        let secs = period_seconds(*p, next, total).unwrap_or(0.0);
        if best.is_none_or(|(_, s)| secs > s) {
            best = Some((*p, secs));
        }
    }
    let Some((period, seconds)) = best else { return Ok(Manifest { live, seconds: total.unwrap_or(0.0), representations: Vec::new() }) };
    let seconds = if seconds > 0.0 { seconds } else { total.unwrap_or(0.0) };
    let period_base = base_at(period, &mpd_base);
    let mut out = Manifest { live, seconds, representations: Vec::new() };
    let period_template = Template::default();
    let period_template = match child(period, "SegmentTemplate") {
        Some(t) => period_template.over(t),
        None => period_template,
    };
    for set in children(period, "AdaptationSet") {
        let set_base = base_at(set, &period_base);
        let set_template = match child(set, "SegmentTemplate") {
            Some(t) => period_template.clone().over(t),
            None => period_template.clone(),
        };
        let set_list = child(set, "SegmentList");
        let set_protected = child(set, "ContentProtection").is_some();
        let role = child(set, "Role").and_then(|r| r.attribute("value"));
        let main = matches!(role, None | Some("main"));
        let set_hdr = set.descendants().any(|d| {
            d.is_element() && matches!(d.tag_name().name(), "EssentialProperty" | "SupplementalProperty") && d.attribute("schemeIdUri").is_some_and(|s| s.ends_with("TransferCharacteristics")) && matches!(d.attribute("value"), Some("16" | "18"))
        });
        for rep in children(set, "Representation") {
            let attr = |n: &str| rep.attribute(n).or_else(|| set.attribute(n));
            let mime = attr("mimeType").unwrap_or("").to_string();
            let codecs = attr("codecs").unwrap_or("").to_string();
            let content = set.attribute("contentType").unwrap_or("");
            let kind = if content == "video" || mime.starts_with("video/") {
                Kind::Video
            } else if content == "audio" || mime.starts_with("audio/") {
                Kind::Audio
            } else {
                Kind::Other
            };
            let id = rep.attribute("id").unwrap_or("").to_string();
            let bandwidth = rep.attribute("bandwidth").and_then(|v| v.parse().ok()).unwrap_or(0);
            let rep_base = base_at(rep, &set_base);
            let template = match child(rep, "SegmentTemplate") {
                Some(t) => set_template.clone().over(t),
                None => set_template.clone(),
            };
            let list = child(rep, "SegmentList").or(set_list);
            let (track, shift) = if template.media.is_some() {
                templated(&template, &rep_base, &id, bandwidth, seconds)
            } else if let Some(list) = list {
                (listed(list, &rep_base), 0.0)
            } else {
                (Track { init: None, parts: vec![Part::whole(rep_base.to_string())], wrapping: Wrapping::Whole, codecs: String::new(), bandwidth: 0 }, 0.0)
            };
            let track = Track { codecs: codecs.clone(), bandwidth, ..track };
            let fps = attr("frameRate").and_then(|f| match f.split_once('/') {
                Some((a, b)) => Some(a.parse::<f32>().ok()? / b.parse::<f32>().ok()?.max(1.0)),
                None => f.parse().ok(),
            });
            out.representations.push(Representation {
                id,
                kind,
                bandwidth,
                width: attr("width").and_then(|v| v.parse().ok()).unwrap_or(0),
                height: attr("height").and_then(|v| v.parse().ok()).unwrap_or(0),
                fps,
                codecs,
                mime,
                language: set.attribute("lang").map(str::to_string),
                main,
                protected: set_protected || child(rep, "ContentProtection").is_some(),
                hdr: set_hdr,
                track,
                shift,
            });
        }
    }
    Ok(out)
}

fn templated(t: &Template, base: &Url, id: &str, bandwidth: u64, seconds: f64) -> (Track, f64) {
    let timescale = t.timescale.unwrap_or(1).max(1);
    let start = t.start_number.unwrap_or(1);
    let pto = t.pto.unwrap_or(0);
    let media = t.media.as_deref().unwrap_or("");
    let at = |s: String| base.join(&s).map(|u| u.to_string()).unwrap_or(s);
    let init = if let Some(init) = &t.initialization {
        Some(Part::whole(at(fill(init, id, bandwidth, 0, 0))))
    } else {
        t.init_child.as_ref().map(|(src, r)| Part { url: at(fill(src, id, bandwidth, 0, 0)), range: *r })
    };
    let mut parts = Vec::new();
    // At most this many pieces: a broken manifest must not fill memory.
    const MOST: usize = 200_000;
    if let Some(timeline) = &t.timeline {
        let end = pto + (seconds * timescale as f64).round() as u64;
        let mut time = 0u64;
        let mut number = start;
        for (i, &(t0, d, r)) in timeline.iter().enumerate() {
            if let Some(t0) = t0 {
                time = t0;
            }
            if d == 0 {
                continue;
            }
            let repeats = if r >= 0 {
                r as u64
            } else {
                // Until the next S, or the end of the period.
                let until = timeline.get(i + 1).and_then(|n| n.0).unwrap_or(end);
                until.saturating_sub(time).div_ceil(d).saturating_sub(1)
            };
            for _ in 0..=repeats {
                if parts.len() >= MOST {
                    break;
                }
                parts.push(Part::whole(at(fill(media, id, bandwidth, number, time))));
                time += d;
                number += 1;
            }
        }
    } else if let Some(d) = t.duration.filter(|d| *d > 0) {
        let count = ((seconds * timescale as f64) / d as f64).ceil().max(1.0) as u64;
        for n in 0..count.min(MOST as u64) {
            parts.push(Part::whole(at(fill(media, id, bandwidth, start + n, pto + n * d))));
        }
    }
    (Track { init, parts, wrapping: Wrapping::Fmp4, codecs: String::new(), bandwidth }, pto as f64 / timescale as f64)
}

fn listed(list: Node, base: &Url) -> Track {
    let at = |s: &str| base.join(s).map(|u| u.to_string()).unwrap_or_else(|_| base.to_string());
    let init = child(list, "Initialization").map(|i| Part { url: i.attribute("sourceURL").map_or_else(|| base.to_string(), at), range: i.attribute("range").and_then(range) });
    let parts = children(list, "SegmentURL").map(|s| Part { url: s.attribute("media").map_or_else(|| base.to_string(), at), range: s.attribute("mediaRange").and_then(range) }).collect();
    Track { init, parts, wrapping: Wrapping::Fmp4, codecs: String::new(), bandwidth: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://cdn.example.com/vod/42/manifest.mpd?sig=abc").unwrap()
    }

    #[test]
    fn durations_read_as_seconds() {
        assert_eq!(duration("PT3.0S"), Some(3.0));
        assert_eq!(duration("PT1H2M3.5S"), Some(3723.5));
        assert_eq!(duration("P1DT1S"), Some(86401.0));
        assert_eq!(duration("PT0S"), Some(0.0));
        assert_eq!(duration("3"), None);
    }

    #[test]
    fn templates_are_filled_in() {
        assert_eq!(fill("seg-$RepresentationID$-$Number%05d$.m4s", "v1", 0, 7, 0), "seg-v1-00007.m4s");
        assert_eq!(fill("t/$Time$/$Bandwidth$.m4s?x=$$", "a", 128000, 0, 90000), "t/90000/128000.m4s?x=$");
        assert_eq!(fill("$Number$", "", 0, 12, 0), "12");
    }

    const TIMELINE: &str = r#"<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT10S">
 <BaseURL>media/</BaseURL>
 <Period id="0">
  <AdaptationSet contentType="video" mimeType="video/mp4" frameRate="30000/1001">
   <SegmentTemplate timescale="1000" initialization="$RepresentationID$/init.mp4" media="$RepresentationID$/$Time$.m4s" presentationTimeOffset="500">
    <SegmentTimeline><S t="500" d="4000" r="1"/><S d="2000"/></SegmentTimeline>
   </SegmentTemplate>
   <Representation id="1080" bandwidth="5000000" width="1920" height="1080" codecs="avc1.640028"/>
   <Representation id="720" bandwidth="2500000" width="1280" height="720" codecs="avc1.64001f"/>
  </AdaptationSet>
  <AdaptationSet contentType="audio" mimeType="audio/mp4" lang="en">
   <Role schemeIdUri="urn:mpeg:dash:role:2011" value="main"/>
   <SegmentTemplate timescale="48000" duration="192000" startNumber="1" initialization="a/init.mp4" media="a/$Number$.m4s"/>
   <Representation id="aac" bandwidth="128000" codecs="mp4a.40.2"/>
  </AdaptationSet>
  <AdaptationSet contentType="video" mimeType="video/mp4">
   <ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>
   <Representation id="drm" bandwidth="9000000" width="3840" height="2160" codecs="hvc1"><BaseURL>drm.mp4</BaseURL></Representation>
  </AdaptationSet>
 </Period>
</MPD>"#;

    #[test]
    fn a_manifest_lists_its_representations_and_their_pieces() {
        let m = parse(TIMELINE, &base()).expect("parses");
        assert!(!m.live);
        assert_eq!(m.seconds, 10.0);
        assert_eq!(m.representations.len(), 4);
        let v = &m.representations[0];
        assert_eq!((v.kind, v.width, v.height, v.bandwidth), (Kind::Video, 1920, 1080, 5_000_000));
        assert!((v.fps.unwrap() - 29.97).abs() < 0.01);
        assert_eq!(v.track.init.as_ref().unwrap().url, "https://cdn.example.com/vod/42/media/1080/init.mp4");
        let urls: Vec<&str> = v.track.parts.iter().map(|p| p.url.as_str()).collect();
        assert_eq!(urls, ["https://cdn.example.com/vod/42/media/1080/500.m4s", "https://cdn.example.com/vod/42/media/1080/4500.m4s", "https://cdn.example.com/vod/42/media/1080/8500.m4s"]);
        assert_eq!(v.shift, 0.5);
        let a = &m.representations[2];
        assert_eq!(a.kind, Kind::Audio);
        assert_eq!(a.language.as_deref(), Some("en"));
        assert!(a.main);
        // 10 s in pieces of 4 s: three.
        assert_eq!(a.track.parts.len(), 3);
        assert_eq!(a.track.parts[2].url, "https://cdn.example.com/vod/42/media/a/3.m4s");
        let drm = &m.representations[3];
        assert!(drm.protected);
        assert_eq!(drm.track.wrapping, Wrapping::Whole);
        assert_eq!(drm.track.parts[0].url, "https://cdn.example.com/vod/42/media/drm.mp4");
    }

    #[test]
    fn repeats_to_the_end_and_lists_and_whole_files() {
        let text = r#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" mediaPresentationDuration="PT9S">
 <Period>
  <AdaptationSet mimeType="video/mp4">
   <Representation id="v" bandwidth="1" width="640" height="360">
    <SegmentTemplate timescale="1" media="v-$Number$.m4s" initialization="v-init.m4s"><SegmentTimeline><S t="0" d="2" r="-1"/></SegmentTimeline></SegmentTemplate>
   </Representation>
   <Representation id="l" bandwidth="1">
    <BaseURL>https://other.example.com/file.mp4</BaseURL>
    <SegmentList><Initialization range="0-99"/><SegmentURL mediaRange="100-1099"/><SegmentURL mediaRange="1100-2099"/></SegmentList>
   </Representation>
  </AdaptationSet>
  <AdaptationSet mimeType="audio/mp4"><Representation id="w" bandwidth="1"><BaseURL>audio.m4a</BaseURL><SegmentBase indexRange="0-500"/></Representation></AdaptationSet>
 </Period>
</MPD>"#;
        let m = parse(text, &base()).expect("parses");
        // r=-1: pieces of 2 s until 9 s.
        assert_eq!(m.representations[0].track.parts.len(), 5);
        let l = &m.representations[1].track;
        assert_eq!(l.init, Some(Part { url: "https://other.example.com/file.mp4".into(), range: Some((0, 100)) }));
        assert_eq!(l.parts[1].range, Some((1100, 1000)));
        let w = &m.representations[2];
        assert_eq!(w.track.wrapping, Wrapping::Whole);
        assert_eq!(w.track.parts[0].url, "https://cdn.example.com/vod/42/audio.m4a");
        assert!(parse("<html/>", &base()).is_err());
    }
}
