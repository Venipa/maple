use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    fonts();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        sweeper();
    }

    // `dx serve --hot-patch` builds in the `desktop-dev` profile and links its own Windows
    // resources, so embedding ours as well fails the link with duplicate VERSIONINFO/ICON.
    // shortcut: detects dx by the profile name in OUT_DIR, revisit if dx exposes a build env var.
    let under_dx = env::var("OUT_DIR").is_ok_and(|out| out.contains("desktop-dev"));
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && !under_dx {
        let icon = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/windows/maple.ico"
        );
        println!("cargo:rerun-if-changed={icon}");
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(icon);
        resource.set("ProductName", "Maple");
        resource.set("FileDescription", "Maple");
        resource.compile().expect("cannot embed the windows icon");
    }
}

/// Carries the unpacker of the setup along, which takes the last files away behind a removal. The packaging builds it
/// first and names it in `MAPLE_SWEEPER`. Any other build has an empty one, and its removal says that it cannot.
fn sweeper() {
    println!("cargo:rerun-if-env-changed=MAPLE_SWEEPER");
    let sweeper = env::var_os("MAPLE_SWEEPER").map_or_else(Vec::new, |path| {
        println!("cargo:rerun-if-changed={}", PathBuf::from(&path).display());
        fs::read(path).expect("cannot read the sweeper")
    });
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets the output"));
    fs::write(out.join("sweeper.exe"), sweeper).expect("cannot write the sweeper");
}

fn fonts() {
    let assets = workspace().join("assets/fonts");

    let faces = embed::folder(&assets, "ttf");
    let embedded = embed::embedded(&faces, |item| format!("fonts/{}.ttf", item.name));
    let source = format!("const FONTS: &[(&str, &[u8])] = {embedded};\n");

    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets the output")).join("fonts.rs");
    fs::write(&out, source).expect("cannot write the font registry");
    println!("cargo:rerun-if-changed=build.rs");
}

/// The workspace root, taken from the crate's own manifest directory without touching the
/// filesystem, since `canonicalize` fails on a shared drive inside a Windows VM.
fn workspace() -> PathBuf {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo names the crate"));
    manifest
        .ancestors()
        .nth(2)
        .expect("the crate lives two levels under the workspace")
        .to_path_buf()
}
