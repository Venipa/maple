//! What the two windows of the setup share: how one is opened and placed, its colours, its frame,
//! its keys and its parts.

use std::borrow::Cow;
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use gpui::accesskit::{Role, Toggled};
use gpui::prelude::*;
use gpui::{
    App, Application, Bounds, BoxShadow, Context, DisplayId, Div, ElementId, FocusHandle,
    FontWeight, KeyDownEvent, MouseButton, Pixels, Point, QuitMode, SharedString, Size, Stateful,
    Task, TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowControlArea,
    WindowOptions, div, img, linear_color_stop, linear_gradient, point, px, relative, size, svg,
};
use i18n::t;
use ui::{ActiveTheme as _, Brand, Button, Checkbox, Text, Theme};

pub(super) const WIDTH: f32 = 440.;
/// The window of an installation, as large as the unpacker's.
pub(super) const INSTALLING: f32 = 220.;
/// The window that asks before Maple is removed.
pub(super) const REMOVING: f32 = 196.;
/// The window that says in two buttons what is in the way.
pub(super) const SMALL: Size<Pixels> = size(px(400.), px(168.));
/// The mark beside the title of a large and of a small window.
pub(super) const MARK: Pixels = px(62.);
pub(super) const MARK_SMALL: Pixels = px(48.);
/// Between two buttons of the foot.
pub(super) const GAP: Pixels = px(6.);
/// Buttons and rows.
pub(super) const RADIUS: Pixels = px(10.);
/// The main button's side padding.
const MAIN_PAD: Pixels = px(18.);
const PAD: Pixels = px(24.);
const HEAD_GAP: Pixels = px(15.);
/// Room the title leaves to the close button.
const HEAD_END: Pixels = px(20.);
const TITLE_LEADING: f32 = 1.3;
const LEADING: f32 = 1.5;
const CLOSE: (Pixels, Pixels) = (px(36.), px(29.));
const CLOSE_ICON: Pixels = px(12.);
const GLOW_REACH: f32 = 230.;
/// The two leaves: where each sits as parts of the window, its size, tilt and opacity.
const LEAVES: [(f32, f32, f32, f32, f32); 2] =
    [(0.66, -0.12, 48., 25., 0.22), (0.94, 0.36, 34., -35., 0.18)];
const RING: Pixels = px(2.);
/// The room a tick box's ring keeps around the box and its label. Margins give it back to the row.
const CHECK_PAD: (Pixels, Pixels) = (px(5.), px(3.));
/// The corner of the ring around a tick box, the box's own plus that room, and of the close button.
const SMALL_RADIUS: Pixels = px(8.);
/// The default typeface when it is installed, else the bundled one, as in Maple itself.
const PREFERRED_FONT: &str = "Bear Sans UI";
const FONT: &str = "Inter";
/// How often a window looks for news from the thread that works.
const POLL: Duration = Duration::from_millis(30);
/// How long a button does nothing that has just taken another one's place, so the second half
/// of a double click cannot press it.
pub(super) const HELD: Duration = Duration::from_millis(500);

/// A window of the setup, as the frame and the keys see it.
pub(super) trait Pages: Render {
    /// The handle that has the keys while no control does, so Enter means the main button.
    fn focus(&self) -> &FocusHandle;
    /// Enter with no control focused.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// The close button and Alt+F4. Quits once nothing speaks against it.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Whether the close button does anything now.
    fn closable(&self) -> bool;
}

/// Opens the one window of this process, `first` large and at `at` (pixels of the screen) or
/// centred, and returns once the app has quit. `shown` runs on a thread of its own after the
/// window's first frame.
pub(super) fn run<V: Pages>(
    app: Application,
    first: Size<Pixels>,
    at: Option<(i32, i32)>,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
    shown: impl FnOnce() + Send + 'static,
) {
    app.run(move |cx: &mut App| {
        i18n::set(i18n::resolve(""));
        // The pack the approved design was drawn with.
        icons::set("solar");
        if let Err(error) = load_fonts(cx) {
            log::error!("setup: cannot load the fonts: {error:#}");
        }
        cx.set_quit_mode(QuitMode::LastWindowClosed);
        let spot = at.and_then(spot);
        let bounds = match spot {
            Some((_, origin)) => Bounds {
                origin,
                size: first,
            },
            None => Bounds::centered(None, first, cx),
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id: spot.map(|(display, _)| display),
            titlebar: Some(TitlebarOptions {
                title: Some(t!("setup-window")),
                appears_transparent: true,
                ..Default::default()
            }),
            is_resizable: false,
            app_owns_titlebar_drag: true,
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            dress(window, cx);
            window
                .observe_window_appearance(|window, cx| {
                    dress(window, cx);
                    window.refresh();
                })
                .detach();
            let view = cx.new(|cx| build(window, cx));
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                weak.update(cx, |view, cx| view.close(window, cx)).ok();
                false
            });
            window.on_next_frame(move |_, _| {
                if let Err(error) = std::thread::Builder::new().spawn(shown) {
                    log::error!("setup: cannot say the window is there: {error}");
                }
            });
            view
        });
        // Dropping the task would cancel the window.
        cx.spawn(async move |cx| {
            let opened = opened.await;
            cx.update(|cx| match opened {
                Ok(_) => cx.activate(true),
                Err(error) => {
                    log::error!("setup: cannot open the window: {error:#}");
                    cx.quit();
                }
            });
        })
        .detach();
    });
}

/// Runs `job` on a thread of its own and hands what it tells to `hear` on the window's thread,
/// for as long as the returned task is kept.
pub(super) fn off_thread<V: 'static, M: Send + 'static>(
    job: impl FnOnce(&dyn Fn(M)) + Send + 'static,
    hear: fn(&mut V, M, &mut Window, &mut Context<V>),
    window: &Window,
    cx: &mut Context<V>,
) -> Task<()> {
    let (send, news) = mpsc::channel();
    let spawned = std::thread::Builder::new().spawn(move || {
        // A send fails only when the window has stopped listening.
        job(&move |message| drop(send.send(message)));
    });
    if let Err(error) = spawned {
        log::error!("setup: cannot start a thread: {error}");
    }
    cx.spawn_in(window, async move |this, cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            loop {
                match news.try_recv() {
                    Ok(message) => {
                        let heard = this.update_in(cx, |view, window, cx| {
                            hear(view, message, window, cx);
                            cx.notify();
                        });
                        if heard.is_err() {
                            return;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
        }
    })
}

/// The typeface of the windows.
pub(super) fn face(cx: &App) -> SharedString {
    let installed = cx
        .text_system()
        .all_font_names()
        .iter()
        .any(|name| name.eq_ignore_ascii_case(PREFERRED_FONT));
    match installed {
        true => PREFERRED_FONT.into(),
        false => FONT.into(),
    }
}

/// The whole window: the backdrop, the page over it and the close button.
pub(super) fn frame<V: Pages>(
    view: &V,
    face: SharedString,
    page: impl IntoElement,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let theme = *cx.theme();
    let brand = Brand::of(&theme);
    let closable = view.closable();
    let close = div()
        .id("setup-close")
        .role(Role::Button)
        .aria_label(t!("setup-close"))
        .absolute()
        .top_0()
        .right_0()
        .w(CLOSE.0)
        .h(CLOSE.1)
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .child(
            svg()
                .path(icons::path("icons/x.svg"))
                .size(CLOSE_ICON)
                .text_color(match closable {
                    true => brand.detail,
                    false => brand.detail.opacity(0.4),
                }),
        )
        .rounded(SMALL_RADIUS)
        .when(closable, |this| {
            // Drawn inwards: in the corner of the window an outer ring is cut off.
            let ring = BoxShadow {
                inset: true,
                ..ring(&theme)
            };
            this.cursor_pointer()
                .tab_index(0)
                .hover(move |style| style.bg(brand.row_hover))
                .focus_visible(move |style| style.shadow(vec![ring]))
                .on_mouse_down(MouseButton::Left, keep_keys)
                .on_click(cx.listener(|view, _, window, cx| view.close(window, cx)))
        });

    div()
        .id("setup")
        .role(Role::Dialog)
        .aria_label(t!("setup-window"))
        .track_focus(view.focus())
        .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
            let key = &event.keystroke;
            match key.key.as_str() {
                "tab" if key.modifiers.shift => window.focus_prev(cx),
                "tab" => window.focus_next(cx),
                "escape" => view.escape(window, cx),
                // A focused control takes Enter itself, and a held key presses once.
                "enter" if view.focus().is_focused(window) && !event.is_held => {
                    view.enter(window, cx)
                }
                _ => return,
            }
            cx.stop_propagation();
        }))
        .relative()
        .size_full()
        .overflow_hidden()
        .font_family(face)
        .text_size(theme.text(Text::Body))
        .line_height(relative(LEADING))
        .text_color(brand.title)
        .bg(linear_gradient(
            180.,
            linear_color_stop(brand.cream_top, 0.),
            linear_color_stop(brand.cream_bottom, 1.),
        ))
        .children(brand.glows(GLOW_REACH))
        .children(LEAVES.map(|(x, y, side, tilt, opacity)| {
            div()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .child(brand.leaf(side, tilt, opacity))
        }))
        .child(
            div()
                .absolute()
                .inset_0()
                .p(PAD)
                .flex()
                .flex_col()
                .child(page),
        )
        .child(close)
}

/// The mark, a title and the line under it. The window is dragged by it.
pub(super) fn header(
    mark: Pixels,
    title: SharedString,
    line: SharedString,
    cx: &App,
) -> impl IntoElement {
    let brand = Brand::of(cx.theme());
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(HEAD_GAP)
        .pr(HEAD_END)
        .window_control_area(WindowControlArea::Drag)
        .child(img(Brand::sharp_mark(mark)).size(mark).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(heading(title, Text::Title, cx))
                .child(
                    div()
                        .id("setup-line")
                        .role(Role::Status)
                        .aria_label(line.clone())
                        .text_color(brand.detail)
                        .child(line),
                ),
        )
}

/// A page's title, set in `step`.
pub(super) fn heading(title: SharedString, step: Text, cx: &App) -> impl IntoElement {
    div()
        .id("setup-title")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(title.clone())
        .text_size(cx.theme().text(step))
        .line_height(relative(TITLE_LEADING))
        .font_weight(FontWeight::BOLD)
        .child(title)
}

/// The empty middle of a page, by which the window is dragged too.
pub(super) fn gap() -> impl IntoElement {
    div().flex_1().window_control_area(WindowControlArea::Drag)
}

/// The main button, flat coral.
pub(super) fn main_button(
    id: impl Into<ElementId>,
    label: SharedString,
    press: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let button = Button::new(id).label(label).px(MAIN_PAD).on_click(press);
    Brand::of(theme).primary(button, false, theme.radius)
}

/// The other button, an edge only.
pub(super) fn edge_button(id: impl Into<ElementId>, label: SharedString, cx: &App) -> Button {
    Brand::of(cx.theme()).outlined(Button::new(id).label(label).outline())
}

/// A tick box of a page, reachable with Tab.
pub(super) fn check(id: &'static str, checked: bool, label: SharedString, cx: &App) -> Checkbox {
    let theme = cx.theme();
    let ring = ring(theme);
    Checkbox::new(id, checked)
        .label(label)
        .edge(Brand::of(theme).muted)
        .text_size(theme.text(Text::Body))
        .text_color(Brand::of(theme).detail)
        .px(CHECK_PAD.0)
        .mx(-CHECK_PAD.0)
        .py(CHECK_PAD.1)
        .my(-CHECK_PAD.1)
        .rounded(SMALL_RADIUS)
        .tab_index(0)
        .focus_visible(move |style| style.shadow(vec![ring]))
        .on_mouse_down(MouseButton::Left, keep_keys)
}

/// One of a set of choices as a whole row, with its mark. The caller adds what a click does.
pub(super) fn choice(
    id: &'static str,
    on: bool,
    title: SharedString,
    detail: SharedString,
    cx: &App,
) -> Stateful<Div> {
    const DOT: (Pixels, Pixels) = (px(16.), px(8.));
    let theme = cx.theme();
    let brand = Brand::of(theme);
    let ring = ring(theme);
    let mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(DOT.0)
        .rounded_full()
        .border_2()
        .border_color(match on {
            true => brand.coral,
            false => brand.muted,
        })
        .when(on, |this| {
            this.child(div().size(DOT.1).rounded_full().bg(brand.coral))
        });
    div()
        .id(id)
        .role(Role::RadioButton)
        .aria_toggled(Toggled::from(on))
        .aria_label(title.clone())
        .aria_description(detail.clone())
        .flex()
        .items_center()
        .gap(px(10.))
        .mt(px(8.))
        .py(px(7.))
        .pl(px(12.))
        .pr(px(8.))
        .rounded(RADIUS)
        .border_1()
        .border_color(match on {
            true => brand.coral,
            false => brand.outline,
        })
        .bg(brand.row)
        .hover(move |style| style.bg(brand.row_hover))
        .line_height(relative(1.35))
        .text_color(brand.outline_text)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |style| style.shadow(vec![ring]))
        .on_mouse_down(MouseButton::Left, keep_keys)
        .child(mark)
        .child(
            div().flex_1().min_w_0().child(title).child(
                div()
                    .text_size(theme.text(Text::Small))
                    .line_height(relative(LEADING))
                    .text_color(brand.detail)
                    .child(detail),
            ),
        )
}

/// The ring of a control the keyboard is on, as `ui::Button` draws it.
fn ring(theme: &Theme) -> BoxShadow {
    BoxShadow {
        color: theme.muted_foreground.opacity(0.7),
        offset: point(Pixels::ZERO, Pixels::ZERO),
        blur_radius: Pixels::ZERO,
        spread_radius: RING,
        inset: false,
    }
}

/// A click leaves the keys where they are, so Enter goes on meaning the main button.
fn keep_keys(_: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App) {
    window.prevent_default();
    cx.stop_propagation();
}

/// Sets the theme the parts read to the onboarding's colours, for the appearance of the system.
fn dress(window: &mut Window, cx: &mut App) {
    let mut theme = match window.appearance() {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Theme::dark(),
        WindowAppearance::Light | WindowAppearance::VibrantLight => Theme::light(),
    };
    let brand = Brand::of(&theme);
    theme.background = brand.cream_bottom;
    theme.foreground = brand.title;
    theme.muted = brand.dot_off;
    theme.muted_foreground = brand.detail;
    theme.border = brand.outline;
    theme.primary = brand.coral;
    theme.primary_hover = brand.coral_hover;
    theme.primary_foreground = brand.on_accent;
    theme.radius = RADIUS;
    window.set_rem_size(theme.font_size);
    cx.set_global(theme);
}

/// Loads the fonts of the asset source the app was built with.
fn load_fonts(cx: &App) -> gpui::Result<()> {
    let assets = cx.asset_source();
    let mut fonts: Vec<Cow<'static, [u8]>> = Vec::new();
    for path in assets.list("fonts/")? {
        fonts.extend(assets.load(&path)?);
    }
    cx.text_system().add_fonts(fonts)
}

/// The display a point of the screen is on and that point in the display's logical pixels, which
/// is how a window is placed.
#[cfg(windows)]
fn spot((x, y): (i32, i32)) -> Option<(DisplayId, Point<Pixels>)> {
    #[repr(C)]
    struct At {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MonitorFromPoint(at: At, flags: u32) -> isize;
    }
    #[link(name = "shcore")]
    unsafe extern "system" {
        fn GetDpiForMonitor(monitor: isize, kind: i32, x: *mut u32, y: *mut u32) -> i32;
    }
    const NEAREST: u32 = 2;
    const EFFECTIVE: i32 = 0;
    let (mut across, mut down) = (0, 0);
    // SAFETY: a point passed by value and two numbers that outlive the call, as the functions
    // declare them.
    let (monitor, failed) = unsafe {
        let monitor = MonitorFromPoint(At { x, y }, NEAREST);
        (
            monitor,
            GetDpiForMonitor(monitor, EFFECTIVE, &mut across, &mut down),
        )
    };
    if failed != 0 || across == 0 {
        return None;
    }
    let scale = across as f32 / 96.;
    Some((
        DisplayId::new(monitor as u64),
        point(px(x as f32 / scale), px(y as f32 / scale)),
    ))
}

#[cfg(not(windows))]
fn spot(_: (i32, i32)) -> Option<(DisplayId, Point<Pixels>)> {
    None
}
