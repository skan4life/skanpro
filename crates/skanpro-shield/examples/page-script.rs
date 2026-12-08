//! Prints, as JSON, what Shield would put into the pages of one site. The
//! end-to-end test (`tools/dev/shield-e2e.sh`) runs the result in a real
//! browser engine.
//!
//!   cargo run -p skanpro-shield --example page-script -- \
//!       --pack <folder> [--no-lists] [--on <group>]... [--off <group>]... [--user <filters.txt>] \
//!       --url <address> [--classes a,b] [--ids c,d] [--check <address>,<kind>]...

use skanpro_shield::catalog::{self, Format};
use skanpro_shield::store::Store;
use skanpro_shield::{hide_script, Kind, Shield, Source, Target};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut pack, mut user, mut url, mut lists) = (None, None, None, true);
    let (mut classes, mut ids, mut checks) = (Vec::new(), Vec::new(), Vec::new());
    // The switches that differ from how the browser ships.
    let mut switches = BTreeMap::new();
    let split = |s: String| s.split(',').filter(|p| !p.is_empty()).map(str::to_string).collect::<Vec<_>>();
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--pack" => pack = Some(PathBuf::from(value())),
            "--user" => user = Some(PathBuf::from(value())),
            "--url" => url = Some(value()),
            "--no-lists" => lists = false,
            "--on" => drop(switches.insert(value(), true)),
            "--off" => drop(switches.insert(value(), false)),
            "--classes" => classes = split(value()),
            "--ids" => ids = split(value()),
            "--check" => checks.push(value()),
            other => panic!("unknown option {other}"),
        }
    }
    let url = url.expect("--url");
    let store = Store::new(std::env::temp_dir().join("skanpro-page-script-none"), pack);
    let enabled = if lists { catalog::in_use(&switches) } else { Vec::new() };
    let (mut sources, missing) = store.sources(&enabled);
    if let Some(user) = user {
        let text = std::fs::read_to_string(user).expect("the user filters can be read");
        sources.push(Source { text, trusted: true, format: Format::Adblock, only: None });
    }
    let began = Instant::now();
    let shield = Shield::build(sources, store.resources().as_deref(), Target::Chromium);
    let build_ms = began.elapsed().as_secs_f64() * 1000.0;
    let began = Instant::now();
    let page = shield.page(&url, true).expect("a web address");
    let page_ms = began.elapsed().as_secs_f64() * 1000.0;
    let hide = hide_script(&shield.generic(&classes, &ids, &page.exceptions));
    let verdicts: Vec<_> = checks
        .iter()
        .map(|check| {
            let (address, kind) = check.rsplit_once(',').expect("--check <address>,<kind>");
            let kind = match kind {
                "script" => Kind::Script,
                "image" => Kind::Image,
                "xhr" => Kind::Xhr,
                "subdocument" => Kind::Subdocument,
                "media" => Kind::Media,
                _ => Kind::Other,
            };
            serde_json::json!({ "url": address, "verdict": format!("{:?}", shield.check(address, &url, kind)).chars().take(60).collect::<String>() })
        })
        .collect();
    println!(
        "{}",
        serde_json::json!({
            "host": page.host, "script": page.script, "generic": page.generic, "hide": hide,
            "build_ms": build_ms, "page_ms": page_ms, "missing": missing, "problems": shield.problems, "checks": verdicts,
        })
    );
}
