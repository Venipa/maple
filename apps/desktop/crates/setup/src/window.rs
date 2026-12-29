//! The unpacker's own window, the next one's twin: the logo, what happens and the bar. And the page for what keeps Maple from
//! showing its own.

use std::{
    io,
    path::Path,
    process::Child,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed},
    time::{Duration, Instant},
};

use install::{
    APP, Fault, Packed, code,
    command::Program,
    opening::{self, Came, Opening},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
        Gdi::*,
    },
    System::{
        LibraryLoader::GetModuleHandleW,
        Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    },
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        Controls::{
            DRAWITEMSTRUCT, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
            ODS_FOCUS, ODS_NOFOCUSRECT,
        },
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        Shell::ShellExecuteW,
        WindowsAndMessaging::*,
    },
};

use crate::{
    files,
    paint::{Canvas, Colours, DARK, LIGHT, MARGIN, PROGRESS, Size, TROUBLE, cross},
    text::{face, texts},
};

/// An ampersand in a line of text is one, and no mark of a key. windows-sys has it among a thousand others.
const SS_NOPREFIX: u32 = 0x80;
/// Where a listener gets the setup again.
const DOWNLOAD: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
/// The page's parts, by the number Windows calls a button by.
const MAIN: i32 = 1;
const CLOSE: i32 = 2;
const HEADING: i32 = 3;
const LINE: i32 = 4;
/// Text sizes with their weight, and how tall a line of each is.
const TITLE: Font = Font(20.3, 700, 26.4);
const BODY: Font = Font(12.0, 400, 18.0);
/// From the logo to the text beside it.
const BESIDE: f32 = 15.0;
const BUTTON: f32 = 32.0;

/// Thousandths of the program that are written.
static DONE: AtomicU32 = AtomicU32::new(0);
/// The user closed our window.
static CLOSED: AtomicBool = AtomicBool::new(false);
/// The button of the page that was pressed, [`MAIN`] or [`CLOSE`], which Esc is too.
static PRESSED: AtomicU32 = AtomicU32::new(0);
/// The page's ground as a brush for its texts, and its two fonts: made by [`lay_out`], deleted at the end of [`page`].
static OBJECTS: [AtomicIsize; 3] = [const { AtomicIsize::new(0) }; 3];

/// Size, weight and line height at 96 dpi.
#[derive(Clone, Copy)]
struct Font(f32, i32, f32);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn registry_number(key: &str, name: &str) -> Option<u32> {
    let (mut number, mut size) = (0u32, 4);
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the texts end with NUL, the number with its size.
    let said = unsafe {
        let to = (&raw mut number).cast();
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            to,
            &mut size,
        )
    };
    (said == 0).then_some(number)
}

/// Dark or light as the apps of this PC are; a contrast theme has its own colours and no glow.
fn colours() -> Colours {
    // SAFETY: the structure with its size.
    let contrast = unsafe {
        let mut contrast: HIGHCONTRASTW = std::mem::zeroed();
        contrast.cbSize = size_of::<HIGHCONTRASTW>() as u32;
        let size = contrast.cbSize;
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&raw mut contrast).cast(), 0) != 0
            && contrast.dwFlags & HCF_HIGHCONTRASTON != 0
    };
    if contrast {
        let [ground, text, grey, accent, on_accent] = [
            COLOR_WINDOW,
            COLOR_WINDOWTEXT,
            COLOR_GRAYTEXT,
            COLOR_HIGHLIGHT,
            COLOR_HIGHLIGHTTEXT,
        ]
        // SAFETY: nothing to it.
        .map(|c| swapped(unsafe { GetSysColor(c) }));
        return Colours {
            ground: [ground; 2],
            glows: [(ground, 0.0); 2],
            leaf: None,
            mark: [text; 2],
            title: text,
            text,
            detail: text,
            track: grey,
            accent,
            on_accent,
            outline: (text, 1.0),
            fill: (ground, 1.0),
        };
    }
    let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    match registry_number(key, "AppsUseLightTheme") {
        Some(0) => DARK,
        _ => LIGHT,
    }
}

/// `0xRRGGBB` and Windows' `0xBBGGRR`, either way.
fn swapped(colour: u32) -> u32 {
    colour.swap_bytes() >> 8
}

/// # Safety
/// `window` is one of ours.
unsafe fn scale(window: HWND) -> f32 {
    // SAFETY: as said.
    unsafe { GetDpiForWindow(window) as f32 / 96.0 }
}

/// The page, not the window with the bar.
///
/// # Safety
/// `window` is one of ours.
unsafe fn is_page(window: HWND) -> bool {
    // SAFETY: as said.
    unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) != 0 }
}

fn size_of_window(page: bool) -> &'static Size {
    match page {
        true => &TROUBLE,
        false => &PROGRESS,
    }
}

/// A picture in memory that GDI can write on: what is seen is copied at once, or it would flicker.
struct Picture {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    width: i32,
    height: i32,
}

impl Picture {
    fn of(canvas: &Canvas) -> Picture {
        // SAFETY: the header says how many pixels there are, and they are copied only where there is room for them. All that
        // is made here is given back by `drop`.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: canvas.width,
                biHeight: -canvas.height,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !bits.is_null() {
                let pixels = canvas.pixels.as_ptr();
                std::ptr::copy_nonoverlapping(pixels, bits.cast(), canvas.pixels.len());
            }
            let before = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            Picture {
                dc,
                bitmap,
                before,
                width: canvas.width,
                height: canvas.height,
            }
        }
    }

    /// One line of text in `area`, left, top, width and height at 96 dpi. What does not fit ends with dots.
    fn write(&self, scale: f32, text: &str, area: [f32; 4], font: Font, colour: u32, to: u32) {
        let text = wide(text);
        let [x, y, w, h] = area;
        let [left, top, right, bottom] = [x, y, x + w, y + h].map(|v| (v * scale).round() as i32);
        let mut area = RECT {
            left,
            top,
            right,
            bottom,
        };
        let how = to | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
        // SAFETY: the text ends with NUL; the font is deleted after its only use.
        unsafe {
            let font = made(font, scale);
            let before = SelectObject(self.dc, font);
            SetTextColor(self.dc, swapped(colour));
            DrawTextW(self.dc, text.as_ptr(), -1, &mut area, how);
            SelectObject(self.dc, before);
            DeleteObject(font);
        }
    }

    /// Copies the part from `x`, `y` on to the start of `dc`.
    ///
    /// # Safety
    /// `dc` can be drawn on.
    unsafe fn show(&self, dc: HDC, x: i32, y: i32) {
        let (width, height) = (self.width - x, self.height - y);
        // SAFETY: as said.
        unsafe { BitBlt(dc, 0, 0, width, height, self.dc, x, y, SRCCOPY) };
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: made by `of`, given back once.
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// The font of Windows, for whoever deletes it.
fn made(Font(size, weight, _): Font, scale: f32) -> HFONT {
    let face = wide(face());
    // SAFETY: the name ends with NUL.
    unsafe {
        CreateFontW(
            -(size * scale).round() as i32,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        )
    }
}

/// The window with the bar, `done` thousandths of it, at any size.
fn progress(width: i32, height: i32, scale: f32, c: &Colours, done: u32) -> Picture {
    let size = &PROGRESS;
    let mut canvas = Canvas::new(size, width, height, scale, c);
    canvas.bar(size, done as f32 / 1000.0, c);
    let picture = Picture::of(&canvas);
    let said = texts();
    // Beside the logo, in the middle of its height.
    let x = MARGIN + size.mark + BESIDE;
    let y = MARGIN + (size.mark - TITLE.2 - BODY.2) / 2.0;
    let wide = size.width - x - 2.0 * MARGIN;
    let write =
        |text: &str, area, font, colour, to| picture.write(scale, text, area, font, colour, to);
    write(said.title, [x, y, wide, TITLE.2], TITLE, c.title, DT_LEFT);
    write(
        said.line,
        [x, y + TITLE.2, wide, BODY.2],
        BODY,
        c.detail,
        DT_LEFT,
    );
    let row = [
        MARGIN,
        size.height - 52.0,
        size.width - 2.0 * MARGIN,
        BODY.2,
    ];
    write(said.step, row, BODY, c.detail, DT_LEFT);
    let percent = said.percent.replace("{percent}", &(done / 10).to_string());
    write(&percent, row, BODY, c.text, DT_RIGHT);
    picture
}

/// # Safety
/// `window` is one of ours and `dc` can be drawn on.
unsafe fn draw(window: HWND, dc: HDC) {
    // SAFETY: as said.
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(window, &mut r);
        let (at, c) = (scale(window), colours());
        let picture = match is_page(window) {
            true => Picture::of(&Canvas::new(&TROUBLE, r.right, r.bottom, at, &c)),
            false => progress(r.right, r.bottom, at, &c, DONE.load(Relaxed)),
        };
        picture.show(dc, 0, 0);
    }
}

/// Where a part of the page is, in pixels of its window.
///
/// # Safety
/// `part` is a part of `window`.
unsafe fn place(window: HWND, part: HWND) -> RECT {
    // SAFETY: as said; a rectangle is two points.
    unsafe {
        let mut at: RECT = std::mem::zeroed();
        GetWindowRect(part, &mut at);
        MapWindowPoints(null_mut(), window, (&raw mut at).cast(), 2);
        at
    }
}

/// One of the page's buttons, on the piece of the window that lies under it.
///
/// # Safety
/// `item` is what Windows sent to `window`.
unsafe fn draw_button(window: HWND, item: &DRAWITEMSTRUCT) {
    // SAFETY: as said; the text is cut at the end of its buffer.
    unsafe {
        let (at, c, main) = (scale(window), colours(), item.CtlID == MAIN as u32);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(window, &mut r);
        let place = place(window, item.hwndItem);
        let area = [
            place.left,
            place.top,
            place.right - place.left,
            place.bottom - place.top,
        ]
        .map(|v| v as f32 / at);
        let focus = item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
        let mut canvas = Canvas::new(&TROUBLE, r.right, r.bottom, at, &c);
        canvas.button(area, main, focus, &c);
        let picture = Picture::of(&canvas);
        let mut words = [0u16; 128];
        let length = GetWindowTextW(item.hwndItem, words.as_mut_ptr(), words.len() as i32);
        let words = String::from_utf16_lossy(&words[..length as usize]);
        let colour = if main { c.on_accent } else { c.text };
        picture.write(at, &words, area, BODY, colour, DT_CENTER);
        picture.show(item.hDC, place.left, place.top);
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: called by Windows for a window of ours, with what belongs to the message.
    unsafe {
        let page = is_page(window);
        match message {
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(window, &mut paint);
                draw(window, dc);
                EndPaint(window, &paint);
            }
            WM_PRINTCLIENT => draw(window, w as HDC),
            WM_ERASEBKGND => return 1,
            WM_CLOSE if page => PRESSED.store(CLOSE as u32, Relaxed),
            WM_CLOSE => CLOSED.store(true, Relaxed),
            WM_COMMAND if matches!(w as i32 & 0xffff, MAIN | CLOSE) => {
                PRESSED.store(w as u32 & 0xffff, Relaxed);
            }
            // Enter asks which button it means; without an answer it is the main one, also with the focus on Close.
            DM_GETDEFID if page && matches!(GetDlgCtrlID(GetFocus()), MAIN | CLOSE) => {
                const DC_HASDEFID: LRESULT = 0x534B;
                return DC_HASDEFID << 16 | GetDlgCtrlID(GetFocus()) as LRESULT;
            }
            WM_DRAWITEM => draw_button(window, &*(l as *const DRAWITEMSTRUCT)),
            // The texts lie on the ground of the window: a brush with its picture, moved to where it lies.
            WM_CTLCOLORSTATIC => {
                let (dc, part) = (w as HDC, l as HWND);
                let (c, at) = (colours(), place(window, part));
                let heading = GetDlgCtrlID(part) == HEADING;
                SetTextColor(dc, swapped(if heading { c.title } else { c.detail }));
                SetBkMode(dc, TRANSPARENT as i32);
                SetBrushOrgEx(dc, -at.left, -at.top, null_mut());
                return OBJECTS[0].load(Relaxed);
            }
            // Without a title bar it is moved by its ground.
            WM_NCHITTEST if DefWindowProcW(window, message, w, l) == HTCLIENT as LRESULT => {
                return match on_cross(window, l) {
                    true => HTCLIENT as LRESULT,
                    false => HTCAPTION as LRESULT,
                };
            }
            // Only the cross takes clicks.
            WM_LBUTTONUP => {
                SendMessageW(window, WM_CLOSE, 0, 0);
            }
            // Moved to a screen with another scale: Windows says where it goes there.
            WM_DPICHANGED => {
                let to = &*(l as *const RECT);
                let (width, height) = (to.right - to.left, to.bottom - to.top);
                let how = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(window, null_mut(), to.left, to.top, width, height, how);
                if page {
                    lay_out(window);
                }
                InvalidateRect(window, null(), 0);
            }
            _ => return DefWindowProcW(window, message, w, l),
        }
        0
    }
}

/// Whether the point of a mouse message, in pixels of the screen, lies on the cross.
///
/// # Safety
/// `window` is one of ours.
unsafe fn on_cross(window: HWND, l: LPARAM) -> bool {
    let mut point = POINT {
        x: i32::from(l as i16),
        y: i32::from((l >> 16) as i16),
    };
    // SAFETY: as said.
    let (at, page) = unsafe {
        ScreenToClient(window, &mut point);
        (scale(window), is_page(window))
    };
    let [x, _, _, h] = cross(size_of_window(page));
    point.x as f32 >= x * at && (point.y as f32) < h * at
}

/// A window without a frame in the middle of the screen the pointer is on, not shown yet.
fn open(page: bool) -> HWND {
    // SAFETY: the texts end with NUL; a class that is there is left as it is.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide(&format!("{}Setup", APP.class));
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(proc);
        c.hInstance = instance;
        c.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        // The icon with the number 1.
        c.hIcon = LoadIconW(instance, std::ptr::without_provenance(1));
        c.lpszClassName = class.as_ptr();
        RegisterClassW(&c);
        let title = wide(texts().title);
        let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            style,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        SetWindowLongPtrW(window, GWLP_USERDATA, isize::from(page));
        let mut pointer: POINT = std::mem::zeroed();
        GetCursorPos(&mut pointer);
        let mut screen: MONITORINFO = std::mem::zeroed();
        screen.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(
            MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY),
            &mut screen,
        );
        let area = screen.rcWork;
        let how = SWP_NOZORDER | SWP_NOACTIVATE;
        // There first, to have the scale of that screen.
        SetWindowPos(window, null_mut(), area.left, area.top, 0, 0, how);
        let (at, size) = (scale(window), size_of_window(page));
        let [width, height] = [size.width, size.height].map(|v| (v * at).round() as i32);
        let x = (area.left + area.right - width) / 2;
        let y = (area.top + area.bottom - height) / 2;
        SetWindowPos(window, null_mut(), x, y, width, height, how);
        // Windows 11 rounds the corners; before it the call says no.
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const round).cast(),
            4,
        );
        window
    }
}

fn pump(window: HWND) {
    // SAFETY: a plain message loop.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn show(window: HWND) {
    // SAFETY: a window of ours.
    unsafe {
        ShowWindow(window, SW_SHOW);
        // Painted before the packed file is read: until then it would be black.
        UpdateWindow(window);
        SetForegroundWindow(window);
    }
}

/// What keeps the window of the setup from coming.
enum Trouble {
    Damaged,
    /// Bytes that are needed.
    Room(u64),
    NoStart,
}

/// Title, text and main button of the page.
fn words(trouble: &Trouble, temp: &Path) -> (&'static str, String, &'static str) {
    let said = texts();
    match trouble {
        Trouble::Damaged => (said.damaged, said.damaged_line.to_owned(), said.download),
        Trouble::Room(bytes) => {
            let drive = temp.to_str().and_then(|t| t.get(..1)).unwrap_or("C");
            let size = bytes.div_ceil(1 << 20).to_string();
            let line = said
                .room_line
                .replace("{size}", &size)
                .replace("{drive}", drive);
            (said.room, line, said.again)
        }
        Trouble::NoStart => (said.failed, said.damaged_line.to_owned(), said.download),
    }
}

/// Puts the page's parts in their places for the scale of its screen, with fonts and ground to match.
fn lay_out(window: HWND) {
    // SAFETY: a window of ours with its four parts. What the statics held is deleted once the parts have the new ones.
    unsafe {
        let at = scale(window);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(window, &mut r);
        let picture = Picture::of(&Canvas::new(&TROUBLE, r.right, r.bottom, at, &colours()));
        let objects = [
            CreatePatternBrush(picture.bitmap),
            made(TITLE, at),
            made(BODY, at),
        ];
        // How wide and tall the words of a part are, at most `most` wide.
        let measure = |id: i32, font: HGDIOBJ, most: f32| {
            let mut words = [0u16; 512];
            GetDlgItemTextW(window, id, words.as_mut_ptr(), words.len() as i32);
            let mut area = RECT {
                left: 0,
                top: 0,
                right: (most * at) as i32,
                bottom: 0,
            };
            let before = SelectObject(picture.dc, font);
            let how = DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX;
            DrawTextW(picture.dc, words.as_ptr(), -1, &mut area, how);
            SelectObject(picture.dc, before);
            [area.right, area.bottom].map(|v| (v as f32 / at).ceil())
        };
        let put = |id: i32, font: HGDIOBJ, area: [f32; 4]| {
            let part = GetDlgItem(window, id);
            let [x, y, w, h] = area.map(|v| (v * at).round() as i32);
            SendMessageW(part, WM_SETFONT, font as WPARAM, 0);
            SetWindowPos(part, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        };
        let [_, title, body] = objects;
        let x = MARGIN + TROUBLE.mark + BESIDE;
        let most = TROUBLE.width - x - 1.5 * MARGIN;
        let ([_, one], [_, two]) = (measure(HEADING, title, most), measure(LINE, body, most));
        let y = MARGIN + ((TROUBLE.mark - one - two) / 2.0).max(0.0);
        put(HEADING, title, [x, y, most, one]);
        put(LINE, body, [x, y + one, most, two]);
        // As wide as their words need, from the right edge.
        let y = TROUBLE.height - MARGIN - BUTTON;
        let main = measure(MAIN, body, TROUBLE.width)[0] + 36.0;
        let close = measure(CLOSE, body, TROUBLE.width)[0] + 24.0;
        let right = TROUBLE.width - MARGIN;
        put(MAIN, body, [right - main, y, main, BUTTON]);
        put(CLOSE, body, [right - main - 6.0 - close, y, close, BUTTON]);
        for (kept, new) in OBJECTS.iter().zip(objects) {
            DeleteObject(kept.swap(new as isize, Relaxed) as HGDIOBJ);
        }
    }
}

/// The page, not shown yet, and its main button.
fn compose(trouble: &Trouble, temp: &Path) -> (HWND, HWND) {
    let (title, line, main) = words(trouble, temp);
    let window = open(true);
    // SAFETY: the texts end with NUL, and the numbers are those of no other part.
    unsafe {
        let init = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&init);
        let add = |class: &str, words: &str, style: u32, id: i32| {
            let (class, words) = (wide(class), wide(words));
            CreateWindowExW(
                0,
                class.as_ptr(),
                words.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                window,
                id as usize as HMENU,
                null_mut(),
                null(),
            )
        };
        let button = WS_TABSTOP | BS_OWNERDRAW as u32;
        add("STATIC", title, SS_NOPREFIX, HEADING);
        add("STATIC", &line, SS_NOPREFIX, LINE);
        add("BUTTON", texts().close, button, CLOSE);
        let main = add("BUTTON", main, button, MAIN);
        lay_out(window);
        (window, main)
    }
}

/// True: the main button.
fn page(trouble: &Trouble, temp: &Path) -> bool {
    let (window, main) = compose(trouble, temp);
    PRESSED.store(0, Relaxed);
    // SAFETY: windows of ours; fonts and brush live as long as they do and are deleted after them.
    unsafe {
        show(window);
        SetFocus(main);
        while PRESSED.load(Relaxed) == 0 {
            WaitMessage();
            pump(window);
        }
        DestroyWindow(window);
        for object in &OBJECTS {
            DeleteObject(object.swap(0, Relaxed) as HGDIOBJ);
        }
    }
    PRESSED.load(Relaxed) == MAIN as u32
}

/// The window way: unpack under TEMP, let the program show the setup, clear up.
pub fn run() -> i32 {
    let temp = std::env::temp_dir();
    files::tidy(&temp);
    loop {
        let (trouble, said) = match attempt(&temp) {
            Ok(said) => return said,
            Err((Fault::Stopped, _)) => return code::NOT_ALLOWED,
            Err((Fault::Damaged, _)) => (Trouble::Damaged, code::DAMAGED),
            Err((Fault::Room, size)) => (Trouble::Room(size), code::NO_ROOM),
            Err((Fault::Io(_), _)) => (Trouble::NoStart, code::FAILED),
        };
        if !page(&trouble, &temp) {
            return said;
        }
        if !matches!(trouble, Trouble::Room(_)) {
            let (verb, address) = (wide("open"), wide(DOWNLOAD));
            // SAFETY: the texts end with NUL. Never as an administrator: `main` went on without those rights.
            unsafe {
                ShellExecuteW(
                    null_mut(),
                    verb.as_ptr(),
                    address.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                )
            };
            return said;
        }
    }
}

/// The fault with the bytes that were needed.
fn attempt(temp: &Path) -> Result<i32, (Fault, u64)> {
    let packed = Packed::mine().map_err(|f| (f, 0))?;
    let size = packed.size();
    let fail = |f: Fault| (f, size);
    let folder = files::fresh(temp).map_err(|e| fail(e.into()))?;
    let window = open(false);
    let said = unpack_and_start(window, packed, &folder);
    // SAFETY: a window of ours; a second time it does nothing.
    unsafe { DestroyWindow(window) };
    files::clear(&folder);
    said.map_err(fail)
}

/// Waits until the window of the setup is there or its program has ended. `closed`: the user closed ours meanwhile. The
/// program has shown and done nothing yet: it is ended, or its window would come after the user said no.
fn window_of(
    opening: &Opening,
    child: &mut Child,
    mut closed: impl FnMut() -> bool,
) -> Result<Came, Fault> {
    loop {
        let closed = closed();
        match opening.wait(child, Some(Duration::from_millis(15))) {
            Came::Late if closed => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Fault::Stopped);
            }
            Came::Late => {}
            came => return Ok(came),
        }
    }
}

fn unpack_and_start(window: HWND, packed: Packed, folder: &Path) -> Result<i32, Fault> {
    static WRITTEN: AtomicU64 = AtomicU64::new(0);
    CLOSED.store(false, Relaxed);
    DONE.store(0, Relaxed);
    WRITTEN.store(0, Relaxed);
    let program = folder.join(APP.exe);
    let size = packed.size();
    let to = program.clone();
    let unpacking = std::thread::spawn(move || {
        packed.unpack(&to, &mut |n| {
            WRITTEN.store(n, Relaxed);
            !CLOSED.load(Relaxed)
        })
    });
    let started = Instant::now();
    let mut visible = false;
    while !unpacking.is_finished() {
        // A quick PC never sees it: nothing flashes by.
        if !visible && started.elapsed() > Duration::from_millis(150) {
            visible = true;
            show(window);
        }
        let done = (WRITTEN.load(Relaxed) * 1000 / size) as u32;
        if DONE.swap(done, Relaxed) != done {
            // SAFETY: a window of ours.
            unsafe { InvalidateRect(window, null(), 0) };
        }
        pump(window);
        std::thread::sleep(Duration::from_millis(15));
    }
    unpacking.join().unwrap_or(Err(Fault::Damaged))?;

    // SAFETY: a window of ours.
    let at = unsafe {
        let mut at: RECT = std::mem::zeroed();
        GetWindowRect(window, &mut at);
        at
    };
    let opening = Opening::expect(&opening::of_setup())?;
    let ours = Program::Window {
        setup: std::env::current_exe()?,
        at: Some((at.left, at.top)),
    };
    let mut child = files::unseen(&program).args(ours.words()).spawn()?;
    // SAFETY: nothing to it; the window of the setup may come to the front in our place.
    unsafe { AllowSetForegroundWindow(child.id()) };
    let came = window_of(&opening, &mut child, || {
        pump(window);
        CLOSED.load(Relaxed)
    })?;
    // The other window stands where ours did. Gone, not only hidden: a window that answers nobody would hold others up.
    // SAFETY: a window of ours.
    unsafe { DestroyWindow(window) };
    let said = child.wait()?.code().unwrap_or(code::FAILED);
    if came == Came::Ended && said != code::DONE {
        return Err(io::Error::other("it ended without a window").into());
    }
    Ok(said)
}
