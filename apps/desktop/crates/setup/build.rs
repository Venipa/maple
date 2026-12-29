//! Gives the unpacker what it has no program for yet: its texts from the .ftl files, its logo from the SVG, and its icon,
//! version and manifest.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use resvg::{tiny_skia, usvg};

/// The binary this crate makes.
const BINARY: &str = "maple-setup";
/// The language that has every text.
const ENGLISH: &str = "en-US";
/// The texts of the unpacker: the field in `Texts` and the key in setup.ftl.
const TEXTS: [(&str, &str); 12] = [
    ("title", "setup-window"),
    ("line", "setup-unpacker-line"),
    ("step", "setup-unpacker-step"),
    ("percent", "setup-percent"),
    ("damaged", "setup-damaged-title"),
    ("damaged_line", "setup-damaged"),
    ("room", "setup-room-title"),
    ("room_line", "setup-room"),
    ("failed", "setup-failed-title"),
    ("download", "setup-download-again"),
    ("again", "setup-try-again"),
    ("close", "setup-close"),
];
/// Pixels along each side of the logo that is built in: four times what the window shows at 100 %, so it is only ever made
/// smaller, up to 400 %.
const SIDE: u32 = 248;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=setup.manifest");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets the output"));
    let assets = workspace().join("assets");
    fs::write(out.join("texts.rs"), texts(&assets.join("i18n"))).expect("cannot write the texts");
    logo(&assets.join("brand/maple-mark.svg"), &out);

    let icon = out.join("setup.ico");
    fs::write(&icon, smaller(&assets.join("windows/maple.ico"))).expect("cannot write the icon");
    let manifest = fs::read_to_string("setup.manifest").expect("cannot read setup.manifest");
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().expect("a utf-8 path"))
        .set("ProductName", "Maple")
        .set("FileDescription", "Maple Setup")
        .set_manifest(&manifest)
        .compile_for(BINARY)
        .expect("cannot embed the windows resources");
    // Imports are resolved before `main`: without this a planted cabinet.dll beside the download would load.
    println!("cargo:rustc-link-arg-bin={BINARY}=/DEPENDENTLOADFLAG:0x800");
}

/// The texts as Rust source: English first, then each language with a setup.ftl. A text it does not have is the English
/// one. What only the running unpacker knows stays in braces, such as `{size}`.
fn texts(locales: &Path) -> String {
    let mut all: Vec<(String, Vec<Option<String>>)> = embed::tree(locales, "ftl")
        .into_iter()
        .filter_map(|(locale, items)| {
            let item = items.into_iter().find(|item| item.name == "setup")?;
            println!("cargo:rerun-if-changed={}", item.file.display());
            let source = fs::read_to_string(&item.file)
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", item.file.display()));
            let said = said(&locale, source);
            Some((locale, said))
        })
        .collect();
    let at = all
        .iter()
        .position(|(locale, _)| locale == ENGLISH)
        .unwrap_or_else(|| panic!("assets/i18n/{ENGLISH}/setup.ftl is missing"));
    let (_, english) = all.remove(at);
    let english: Vec<String> = english
        .into_iter()
        .zip(TEXTS)
        .map(|(text, (_, key))| {
            text.unwrap_or_else(|| panic!("assets/i18n/{ENGLISH}/setup.ftl has no usable {key}"))
        })
        .collect();
    all.insert(
        0,
        (
            ENGLISH.to_owned(),
            english.iter().cloned().map(Some).collect(),
        ),
    );

    let mut source = String::from("/// The texts in one language.\npub struct Texts {\n");
    for (field, _) in TEXTS {
        writeln!(source, "    pub {field}: &'static str,").unwrap();
    }
    source.push_str("}\n\n/// Each language with its texts, English first.\n");
    source.push_str("static LANGUAGES: &[(&str, Texts)] = &[\n");
    for (locale, texts) in all {
        writeln!(source, "    ({locale:?}, Texts {{").unwrap();
        for ((field, _), (text, english)) in TEXTS.iter().zip(texts.iter().zip(&english)) {
            let text = text.as_ref().unwrap_or(english);
            writeln!(source, "        {field}: {text:?},").unwrap();
        }
        source.push_str("    }),\n");
    }
    source.push_str("];\n");
    source
}

/// Every text of [`TEXTS`] that `source` has, in that order.
fn said(locale: &str, source: String) -> Vec<Option<String>> {
    let resource = FluentResource::try_new(source)
        .unwrap_or_else(|(_, errors)| panic!("{locale}/setup.ftl cannot be read: {errors:?}"));
    let tag = locale
        .parse()
        .expect("a folder of a language is named by its tag");
    let mut bundle = FluentBundle::new(vec![tag]);
    bundle.set_use_isolating(false);
    bundle
        .add_resource(resource)
        .unwrap_or_else(|errors| panic!("{locale}/setup.ftl names a text twice: {errors:?}"));
    let mut known = FluentArgs::new();
    for name in ["percent", "size", "drive"] {
        known.set(name, format!("{{{name}}}"));
    }
    TEXTS
        .iter()
        .map(|(_, key)| {
            let pattern = bundle.get_message(key)?.value()?;
            let mut errors = Vec::new();
            let text = bundle.format_pattern(pattern, Some(&known), &mut errors);
            if !errors.is_empty() {
                println!("cargo:warning={locale}/setup.ftl: {key} cannot be used: {errors:?}");
            }
            errors.is_empty().then(|| text.into_owned())
        })
        .collect()
}

/// The logo as one byte a pixel, `mark.bin`, and its two colours, `mark.rs`: the lower seven bits say how much of the pixel
/// is covered, the highest one by which colour. As RGBA it would weigh as much as the rest of the unpacker.
fn logo(svg: &Path, out: &Path) {
    println!("cargo:rerun-if-changed={}", svg.display());
    let source = fs::read_to_string(svg).expect("cannot read the logo");
    let tree =
        usvg::Tree::from_str(&source, &usvg::Options::default()).expect("the logo is an svg");
    let mut picture = tiny_skia::Pixmap::new(SIDE, SIDE).expect("a size above zero");
    let scale = SIDE as f32 / tree.size().width();
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut picture.as_mut());

    let rgb = |pixel: &tiny_skia::PremultipliedColorU8| {
        let colour = pixel.demultiply();
        [colour.red(), colour.green(), colour.blue()]
    };
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for pixel in picture.pixels().iter().filter(|pixel| pixel.alpha() == 255) {
        let colour = rgb(pixel);
        if !colours.contains(&colour) {
            colours.push(colour);
        }
    }
    let [one, two] = colours[..] else {
        panic!(
            "the logo has {} colours, the unpacker draws two",
            colours.len()
        );
    };
    let far = |a: [u8; 3], b: [u8; 3]| -> u32 {
        let each = a.into_iter().zip(b);
        each.map(|(a, b)| u32::from(a.abs_diff(b))).sum()
    };
    let bytes: Vec<u8> = picture
        .pixels()
        .iter()
        .map(|pixel| {
            let second = far(rgb(pixel), two) < far(rgb(pixel), one);
            (pixel.alpha() / 2) | (u8::from(second && pixel.alpha() > 1) << 7)
        })
        .collect();
    fs::write(out.join("mark.bin"), bytes).expect("cannot write the logo");
    let number = |[r, g, b]: [u8; 3]| u32::from_be_bytes([0, r, g, b]);
    let source = format!(
        "/// Pixels along each side of [`MARK`].\npub const SIDE: usize = {SIDE};\n\
         /// The colours of the logo, `0xRRGGBB`.\npub const MARK_COLOURS: [u32; 2] = [{:#08x}, {:#08x}];\n\
         /// The logo: seven bits of cover, and the highest bit for the second colour.\n\
         static MARK: &[u8; SIDE * SIDE] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/mark.bin\"));\n",
        number(one),
        number(two)
    );
    fs::write(out.join("mark.rs"), source).expect("cannot write the logo");
}

/// The app's icon in a tenth of its size: the small pictures as they are, the largest packed as PNG, and the one of 128
/// pixels left out, which Windows makes from the largest.
fn smaller(icon: &Path) -> Vec<u8> {
    const HEAD: usize = 6;
    const ENTRY: usize = 16;
    println!("cargo:rerun-if-changed={}", icon.display());
    let whole = fs::read(icon).expect("cannot read the icon");
    let number =
        |at: usize| u32::from_le_bytes(whole[at..at + 4].try_into().expect("four bytes")) as usize;
    let count = usize::from(whole[4]);
    let mut pictures: Vec<([u8; 8], Vec<u8>)> = Vec::new();
    for entry in (0..count).map(|n| HEAD + n * ENTRY) {
        let head: [u8; 8] = whole[entry..entry + 8].try_into().expect("eight bytes");
        let at = number(entry + 12);
        let bytes = &whole[at..at + number(entry + 8)];
        match head[0] {
            0 => pictures.push((head, png(bytes))),
            1..=64 => pictures.push((head, bytes.to_vec())),
            _ => {}
        }
    }
    let mut icon = vec![0, 0, 1, 0, pictures.len() as u8, 0];
    let mut at = HEAD + pictures.len() * ENTRY;
    for (head, bytes) in &pictures {
        icon.extend(head);
        icon.extend((bytes.len() as u32).to_le_bytes());
        icon.extend((at as u32).to_le_bytes());
        at += bytes.len();
    }
    icon.extend(pictures.into_iter().flat_map(|(_, bytes)| bytes));
    icon
}

/// A picture of 256 x 256 as an icon holds it, BGRA from the lowest row up behind a header, as PNG. One that is PNG
/// already stays as it is.
fn png(bytes: &[u8]) -> Vec<u8> {
    const HEADER: usize = 40;
    const LENGTH: usize = 256;
    if bytes.starts_with(b"\x89PNG") {
        return bytes.to_vec();
    }
    let mut picture =
        tiny_skia::Pixmap::new(LENGTH as u32, LENGTH as u32).expect("a size above zero");
    let (pixels, _) = bytes[HEADER..].as_chunks::<4>();
    let rows = pixels[..LENGTH * LENGTH].rchunks(LENGTH);
    for (to, [b, g, r, a]) in picture.pixels_mut().iter_mut().zip(rows.flatten()) {
        *to = tiny_skia::ColorU8::from_rgba(*r, *g, *b, *a).premultiply();
    }
    picture.encode_png().expect("cannot pack the icon")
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
