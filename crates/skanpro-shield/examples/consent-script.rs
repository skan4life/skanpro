//! The script SKANPro runs in a page that shows the marks of a cookie box
//! (D-143), for trying it in a browser outside the app:
//!
//!   cargo run -p skanpro-shield --example consent-script -- <consent folder> <url> [#id|.class ...]
//!
//! With the address of a frame that holds a cookie box of its own
//! (Sourcepoint's, D-148), it is the script for that frame.
use skanpro_shield::consent::Consent;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("consent folder"));
    let url = args.next().expect("url");
    let (mut ids, mut classes) = (Vec::new(), Vec::new());
    for mark in args {
        match mark.split_at(1) {
            ("#", name) => ids.push(name.to_string()),
            (".", name) => classes.push(name.to_string()),
            _ => {}
        }
    }
    let consent = Consent::load(std::fs::read_to_string(dir.join("engine.js")).unwrap(), &std::fs::read_to_string(dir.join("rules.json")).unwrap()).unwrap();
    if skanpro_shield::consent::is_message_frame(&url) {
        eprintln!("a frame with a cookie box of its own");
        print!("{}", consent.frame_script());
        return;
    }
    let mut found = consent.found(&ids, &classes);
    found.extend(consent.for_site(&url));
    eprintln!("{} rules found", found.len());
    print!("{}", consent.script(&found));
}
