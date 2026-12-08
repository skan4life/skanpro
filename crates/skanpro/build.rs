//! On Windows the exe carries its icon, its version details and its manifest
//! (`windows/skanpro.manifest` says what that is for). The compiler for
//! such resources comes with Windows' own build tools, so this is done when
//! building on Windows; a type check from another system goes without.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows/skanpro.manifest");
    println!("cargo:rerun-if-changed=../../assets/icons/skanpro.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The manifest as it goes into the exe: with the version filled
        // in, and without the note at its top, which is for people.
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let text = std::fs::read_to_string("windows/skanpro.manifest").expect("the manifest can be read").replace("{version}", &version);
        let text = match (text.find("<!--"), text.find("-->")) {
            (Some(from), Some(to)) if from < to => format!("{}{}", &text[..from], text[to + 3..].trim_start()),
            _ => text,
        };
        let manifest = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo names a folder for build output")).join("skanpro.manifest");
        std::fs::write(&manifest, text).expect("the manifest can be written");

        let mut resources = winresource::WindowsResource::new();
        resources
            // Number 1, which is what the window asks for (platform/windows, APP_ICON).
            .set_icon("../../assets/icons/skanpro.ico")
            .set_manifest_file(&manifest.to_string_lossy())
            // Windows shows the description wherever it names a running program.
            .set("FileDescription", "SKANPro")
            .set("ProductName", "SKANPro")
            .set("InternalName", "skanpro")
            .set("OriginalFilename", "skanpro.exe");
        resources.compile().expect("the exe's resources compile");
    }
}
