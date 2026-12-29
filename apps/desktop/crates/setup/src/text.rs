//! What the unpacker says, in the language of Windows. build.rs takes the texts from assets/i18n/<locale>/setup.ftl.

use std::sync::OnceLock;

use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

include!(concat!(env!("OUT_DIR"), "/texts.rs"));

/// The language of Windows as far as it is built in, else English.
fn language() -> &'static (&'static str, Texts) {
    static CHOSEN: OnceLock<&(&str, Texts)> = OnceLock::new();
    CHOSEN.get_or_init(|| closest(&of_windows()))
}

/// The texts in the language of Windows.
pub fn texts() -> &'static Texts {
    &language().1
}

/// The font of Windows for that language: Segoe UI has no Chinese, Japanese or Korean, and what Windows takes instead may
/// be the font of another one of them.
pub fn face() -> &'static str {
    match language().0 {
        "ja" => "Yu Gothic UI",
        "ko" => "Malgun Gothic",
        "zh-CN" => "Microsoft YaHei UI",
        _ => "Segoe UI",
    }
}

/// The same language and region, else the same language, else English.
fn closest(wanted: &str) -> &'static (&'static str, Texts) {
    let base = |tag: &str| {
        tag.split('-')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    LANGUAGES
        .iter()
        .find(|(tag, _)| tag.eq_ignore_ascii_case(wanted))
        .or_else(|| LANGUAGES.iter().find(|(tag, _)| base(tag) == base(wanted)))
        .unwrap_or(&LANGUAGES[0])
}

/// The first language Windows shows its own windows in, such as `de-DE`. Empty: it does not say.
fn of_windows() -> String {
    let mut names = [0u16; 256];
    let (mut count, mut length) = (0, names.len() as u32);
    // SAFETY: the buffer with its length in characters; Windows writes names that each end with NUL.
    let said = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            names.as_mut_ptr(),
            &mut length,
        )
    };
    let first = names.split(|&c| c == 0).next().unwrap_or_default();
    match said {
        0 => String::new(),
        _ => String::from_utf16_lossy(first),
    }
}
