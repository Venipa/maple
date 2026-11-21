use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    Anchor, AnyElement, App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable as _, Global, MouseButton, Pixels, Render, ScrollHandle, SharedString, Stateful,
    Window, anchored, deferred, div, point, px,
};
use i18n::t;
use input::{POWERBAR_CONTEXT, PowerbarDetails};
use router::{Destination, navigate};
use state::{Hit, Origin, Playback, Search};
use ui::{
    ActiveTheme as _, Button, Card, Cascade, Dismiss, Input, Kbd, Room, SelectNext, SelectPrevious,
    Spinner, Submit, Text, Unfold, blurring, corners, effects, eyebrow, keep_focus, popover_fill,
    snapped, spoken_vacant,
};

use crate::chrome::Chrome;
use crate::screens::search::hit_card;
use crate::shared::tracks::{PlaybackStatus, playback_status};
use crate::shared::trouble;

/// How many results the dropdown lists, taken from the top of the ranked search.
const MAX_HITS: usize = 6;
/// How many of YouTube's suggestions the dropdown lists above the results.
const MAX_SUGGESTIONS: usize = 4;
/// How wide the field is when the title bar has room for all of it.
const WIDTH: Pixels = px(480.);
/// The least the field narrows to as page controls crowd the title bar.
const MIN_WIDTH: Pixels = px(200.);
/// How tall the results may grow, as a share of the room under the title bar, before they scroll.
const REACH: f32 = 0.6;
/// How hard the frost under the dropdown blurs what it covers.
const FROST: Pixels = px(24.);
/// The gap between the field and the dropdown hanging under it.
const GAP: Pixels = px(4.);

/// The search field in the middle of the title bar and the dropdown that hangs under it while it
/// has the focus: YouTube's suggestions first, then the best results across the library and the
/// catalogue. Below the `Room::Wide` window it folds to an icon that opens the search page.
pub(crate) struct Powerbar {
    /// Whether the field has the focus and has not been dismissed, as of the last frame.
    open: bool,
    /// Set by Escape, Enter or a pick, and dropped once the field lets go of the focus or the
    /// query changes, so the dropdown stays shut meanwhile.
    dismissed: bool,
    /// Whether the window is too narrow for the field, so only the icon is drawn.
    narrow: bool,
    input: Entity<Input>,
    /// The settings page's own search field, which stands in for `input` while settings are
    /// open, so the one field in the title bar searches whatever the window is showing.
    settings_search: Option<Entity<Input>>,
    search: Entity<Search>,
    playback: Entity<Playback>,
    playback_status: PlaybackStatus,
    hits: Vec<Hit>,
    suggestions: Vec<String>,
    cursor: Cursor,
    restore: Option<FocusHandle>,
    scroll: ScrollHandle,
    /// The results' box, stretching to fit as they come and go.
    unfold: Unfold,
    /// The results surfacing one after another as they arrive.
    cascade: Cascade,
}

/// Where the keyboard cursor rests, which is what Enter acts on.
#[derive(Clone, Copy)]
enum Cursor {
    /// On whichever row is first, as the list fills and reorders. Every new query starts here.
    First,
    /// On a row the arrow keys moved to, following it as the list reorders.
    On(usize),
    /// Off the list and in the field, where Enter opens the search page for what is typed.
    Field,
}

/// What a row of the dropdown stands for.
enum Target {
    Suggestion(String),
    Hit(Hit),
}

impl Target {
    /// The key a row keeps across answers, the same one the list is cascaded by.
    fn key(&self) -> String {
        match self {
            Self::Suggestion(text) => suggestion_key(text),
            Self::Hit(hit) => hit.key(),
        }
    }
}

/// What the field asks of the window around it.
pub(crate) enum PowerbarEvent {
    /// Open the search page with the full results for this query, or as it was left when the
    /// query is empty.
    Search(String),
}

struct Installed(Entity<Powerbar>);
impl Global for Installed {}

impl EventEmitter<PowerbarEvent> for Powerbar {}

impl Powerbar {
    pub fn entity(
        search: Entity<Search>,
        playback: Entity<Playback>,
        cx: &mut App,
    ) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let bar = cx.new(|cx| {
                let current_status = playback_status(&playback, cx);

                let input = cx.new(|cx| {
                    Input::new("search-field-hint", cx)
                        .compact()
                        .name("powerbar-title")
                        .icon("icons/search.svg")
                        .shortcut(match cfg!(target_os = "macos") {
                            true => "cmd-k",
                            false => "ctrl-k",
                        })
                        .clearable()
                });
                cx.observe(&input, |this: &mut Powerbar, input, cx| {
                    let query = input.read(cx).text().to_owned();
                    // A new query starts the keyboard cursor over, while a caret move or a
                    // selection in the field leaves it where it was.
                    if this.search.read(cx).query() == query.trim() {
                        return;
                    }
                    this.dismissed = false;
                    this.cursor = Cursor::First;
                    this.scroll.set_offset(point(Pixels::ZERO, Pixels::ZERO));
                    this.search.update(cx, |search, cx| search.ask(&query, cx));
                    // An emptied field goes back to the search history, which no answer brings.
                    if query.trim().is_empty() {
                        this.rebuild_items(cx);
                    }
                    cx.notify();
                })
                .detach();

                cx.observe(&search, |this: &mut Powerbar, _, cx| {
                    this.rebuild_items(cx);
                })
                .detach();

                cx.observe(&playback, |this: &mut Powerbar, playback, cx| {
                    let current = playback_status(&playback, cx);
                    if this.playback_status != current {
                        this.playback_status = current;
                        cx.notify();
                    }
                })
                .detach();

                // An artist or album link in a result navigates on its own, so the dropdown
                // goes away with any move to another page, and the text typed for the page
                // left behind goes with it. The search page keeps what was asked of it.
                cx.observe(&router::trail(cx), |this: &mut Powerbar, trail, cx| {
                    this.dismissed = true;
                    if trail.read(cx).current() != Destination::Search
                        && !this.input.read(cx).text().is_empty()
                    {
                        this.input.update(cx, |input, cx| input.set_text("", cx));
                    }
                    cx.notify();
                })
                .detach();

                Self {
                    open: false,
                    dismissed: false,
                    narrow: false,
                    input,
                    settings_search: None,
                    search,
                    playback,
                    playback_status: current_status,
                    hits: Vec::new(),
                    suggestions: Vec::new(),
                    cursor: Cursor::First,
                    restore: None,
                    scroll: ScrollHandle::new(),
                    unfold: Unfold::default(),
                    cascade: Cascade::default(),
                }
            });
            cx.set_global(Installed(bar));
        }
        cx.global::<Installed>().0.clone()
    }

    /// Hands the field the settings page's search to show while settings are open.
    pub fn set_settings_search(&mut self, input: Entity<Input>, cx: &mut Context<Self>) {
        self.settings_search = Some(input);
        cx.notify();
    }

    /// The settings field when settings are on show and it has been handed over.
    fn settings_field(&self, cx: &App) -> Option<Entity<Input>> {
        self.settings_search
            .clone()
            .filter(|_| router::trail(cx).read(cx).current().in_settings())
    }

    /// The installed field, for the title bar to draw. `None` until the window builds it.
    pub fn installed(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<Installed>()
            .map(|installed| installed.0.clone())
    }

    /// The Search shortcut: puts the cursor in the field, or lets go of it when it is already
    /// there. A window too narrow for the field opens the search page instead.
    pub fn toggle(window: &mut Window, cx: &mut App) {
        let Some(bar) = Self::installed(cx) else {
            return;
        };
        if let Some(field) = bar.read(cx).settings_field(cx) {
            field.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        bar.update(cx, |this, cx| match (this.narrow, this.open) {
            (true, _) => cx.emit(PowerbarEvent::Search(String::new())),
            (false, true) => this.close(window, cx),
            (false, false) => this.show(window, cx),
        });
    }

    /// Focuses the field, remembering where the focus was so closing hands it back.
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let own = self.input.read(cx).focus_handle(cx);
        if !own.is_focused(window) {
            self.restore = window.focused(cx);
        }
        self.dismissed = false;
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Shuts the dropdown and hands the focus back to where it was.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dismissed = true;
        match self.restore.take() {
            Some(focus) => window.focus(&focus, cx),
            None => {
                if self.input.read(cx).focus_handle(cx).is_focused(window) {
                    window.blur(cx);
                }
            }
        }
        cx.notify();
    }

    /// Follows the field's focus: the dropdown opens on the search history or the answers to
    /// what is typed once the field has the focus, and is dropped when it lets go.
    fn follow_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        let focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        if !focused {
            self.dismissed = false;
        }
        let open = focused && !self.dismissed;
        if open == self.open {
            return;
        }
        self.open = open;
        if open {
            self.cursor = Cursor::First;
            self.cascade.clear();
            self.unfold.reset();
            self.scroll.set_offset(point(Pixels::ZERO, Pixels::ZERO));
            self.rebuild_items(cx);
        }
    }

    fn rebuild_items(&mut self, cx: &mut Context<Self>) {
        // A closed dropdown keeps what it had, so an answer that lands later does not reshuffle it.
        if !self.open {
            return;
        }
        let search = self.search.read(cx);
        let (hits, suggestions): (Vec<Hit>, Vec<String>) = match search.query().trim().is_empty() {
            true => (recent(cx), Vec::new()),
            false => (
                search.hits().iter().take(MAX_HITS).cloned().collect(),
                search
                    .suggestions()
                    .iter()
                    .take(MAX_SUGGESTIONS)
                    .cloned()
                    .collect(),
            ),
        };

        // A row the arrow keys moved to keeps the cursor as a new answer reorders the list,
        // and its place does when that row is gone.
        let kept = match self.cursor {
            Cursor::On(idx) => {
                let picked = self.target_at(idx).map(|target| target.key());
                let rows = suggestions.len() + hits.len();
                let found = picked.and_then(|key| {
                    suggestions
                        .iter()
                        .map(|text| suggestion_key(text))
                        .chain(hits.iter().map(Hit::key))
                        .position(|candidate| candidate == key)
                });
                Some(found.or_else(|| rows.checked_sub(1).map(|last| idx.min(last))))
            }
            _ => None,
        };
        self.hits = hits;
        self.suggestions = suggestions;
        if let Some(kept) = kept {
            self.cursor = kept.map_or(Cursor::First, Cursor::On);
            if let Some(idx) = kept {
                self.scroll.scroll_to_item(idx);
            }
        }
        cx.notify();
    }

    /// How many rows the dropdown lists: the suggestions, then the results.
    fn rows(&self) -> usize {
        self.suggestions.len() + self.hits.len()
    }

    fn target_at(&self, idx: usize) -> Option<Target> {
        match self.suggestions.get(idx) {
            Some(text) => Some(Target::Suggestion(text.clone())),
            None => self
                .hits
                .get(idx - self.suggestions.len())
                .cloned()
                .map(Target::Hit),
        }
    }

    /// The row under the keyboard cursor, if there is one.
    fn selected(&self) -> Option<usize> {
        match self.cursor {
            Cursor::First => (self.rows() > 0).then_some(0),
            Cursor::On(idx) => Some(idx),
            Cursor::Field => None,
        }
    }

    /// Moves the keyboard cursor to the row at `idx` and scrolls it into view. The keyboard
    /// itself stays in the field, so typing goes on refining the query.
    fn choose(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.cursor = Cursor::On(idx);
        self.scroll.scroll_to_item(idx);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        let total = self.rows();
        if total == 0 {
            return;
        }
        let idx = match self.selected() {
            None => 0,
            Some(i) => (i + 1).min(total - 1),
        };
        self.choose(idx, cx);
    }

    fn select_previous(
        &mut self,
        _: &SelectPrevious,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self.selected() else {
            return;
        };
        // Up from the first row lets go of the list, the keyboard staying in the field.
        match current.checked_sub(1) {
            Some(idx) => self.choose(idx, cx),
            None => {
                self.cursor = Cursor::Field;
                cx.notify();
            }
        }
    }

    /// Enter: a suggestion searches for it, a song plays at once and anything else opens. With
    /// nothing chosen it opens the search page for what is typed.
    fn activate(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        match self.target() {
            Some(Target::Hit(hit)) => enter_hit(&hit, &self.playback, cx),
            Some(Target::Suggestion(text)) => cx.emit(PowerbarEvent::Search(text)),
            None => {
                let query = self.input.read(cx).text().trim().to_owned();
                cx.emit(PowerbarEvent::Search(query));
            }
        }
        self.close(window, cx);
    }

    /// Ctrl+Enter: opens the page of the chosen result, a song's included.
    fn details(&mut self, _: &PowerbarDetails, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Target::Hit(hit)) = self.target() {
            hit.remember(cx);
            navigate_hit(&hit, cx);
        }
        self.close(window, cx);
    }

    /// Whether the dropdown lists the search history rather than answers to a query.
    fn recalling(&self, cx: &App) -> bool {
        self.input.read(cx).text().trim().is_empty()
    }

    /// Drops `hit` from the search history and the list, the keyboard cursor staying put.
    fn forget(&mut self, hit: &Hit, cx: &mut Context<Self>) {
        hit.forget(cx);
        self.rebuild_items(cx);
    }

    /// The row the keys act on, the one under the keyboard cursor.
    fn target(&self) -> Option<Target> {
        self.selected().and_then(|idx| self.target_at(idx))
    }

    /// Whether `hit` is what plays right now, which turns its play button into pause.
    fn playing(&self, hit: &Hit, cx: &App) -> bool {
        match hit {
            Hit::Song(track) => {
                track.id.is_some()
                    && track.id == self.playback_status.0
                    && self.playback_status.1 == Some(true)
            }
            _ => origin_of(hit).is_some_and(|origin| self.playback.read(cx).engaged(&origin, cx)),
        }
    }

    /// The card for one result, marked when the keyboard cursor rests on it and tinted when it
    /// is the song playing now.
    fn hit_row(
        &self,
        hit: &Hit,
        item_idx: usize,
        total: usize,
        on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_play: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Card {
        let place = self.suggestions.len() + item_idx;
        let chosen = self.selected() == Some(place);
        let current = match hit {
            Hit::Song(track) => track.id.is_some() && track.id == self.playback_status.0,
            _ => false,
        };

        hit_card(hit, item_idx, true, current, cx.theme())
            .chosen(chosen)
            .aria_position_in_set(place + 1)
            .aria_size_of_set(total)
            .when(chosen, |card| {
                card.aria_selected(true).aria_active_descendant()
            })
            .press(on_open)
            .play(self.playing(hit, cx), on_play)
    }

    /// One row per suggestion, each a search for that text.
    fn suggested(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let total = self.rows();
        self.suggestions
            .iter()
            .enumerate()
            .map(|(idx, text)| {
                let shown = self.cascade.level(&suggestion_key(text), window, cx);
                let chosen = self.selected() == Some(idx);
                let asked = text.clone();
                let this = cx.entity();
                let card = Card::new(("powerbar-suggestion", idx), text.clone())
                    .fallback("icons/search.svg")
                    .tucked()
                    .chosen(chosen)
                    .aria_position_in_set(idx + 1)
                    .aria_size_of_set(total)
                    .when(chosen, |card| {
                        card.aria_selected(true).aria_active_descendant()
                    })
                    .press(move |_, window, cx| {
                        this.update(cx, |this, cx| {
                            cx.emit(PowerbarEvent::Search(asked.clone()));
                            this.close(window, cx);
                        });
                    });
                Cascade::surface(card, shown).into_any_element()
            })
            .collect()
    }

    /// One row per result in the order the search ranked them, each wrapped in its entrance.
    /// A row of the search history has a button that drops it.
    fn results(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let total = self.rows();
        let recalling = self.recalling(cx);
        let muted = cx.theme().muted_foreground;
        self.hits
            .iter()
            .enumerate()
            .map(|(item_idx, hit)| {
                let shown = self.cascade.level(&hit.key(), window, cx);
                let opened = hit.clone();
                let played = hit.clone();
                let entered = self.playback.clone();
                let playback = self.playback.clone();
                let open_entity = cx.entity();
                let play_entity = cx.entity();
                let card = self.hit_row(
                    hit,
                    item_idx,
                    total,
                    move |_, window, cx| {
                        enter_hit(&opened, &entered, cx);
                        open_entity.update(cx, |this, cx| this.close(window, cx));
                    },
                    move |_, window, cx| {
                        toggle_hit(&played, &playback, cx);
                        play_entity.update(cx, |this, cx| this.close(window, cx));
                    },
                    cx,
                );
                let forgotten = hit.clone();
                let forget = cx.entity();
                let card = card.when(recalling, |card| {
                    card.collapsed_action(
                        Button::new(("powerbar-forget", item_idx))
                            .ghost()
                            .small()
                            .mr_1()
                            .icon("icons/x.svg")
                            .tooltip("search-forget")
                            .tint(muted)
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                forget.update(cx, |this, cx| this.forget(&forgotten, cx));
                            }),
                    )
                });
                Cascade::surface(card, shown).into_any_element()
            })
            .collect()
    }

    /// What shows under the field while there is a query and nothing to list for it: a spinner
    /// while the answer is on its way, the reason with a retry when the search failed, and "no
    /// matches" once it came back empty.
    fn quiet(&self, cx: &App) -> Option<AnyElement> {
        let search = self.search.read(cx);
        if search.query().is_empty() || self.rows() > 0 {
            return None;
        }
        if search.is_loading() {
            return Some(
                div()
                    .flex()
                    .justify_center()
                    .p(cx.theme().metrics.pad * 2.)
                    .child(Spinner::new("powerbar-loading"))
                    .into_any_element(),
            );
        }
        if let Some(reason) = search.error() {
            let again = self.search.clone();
            let query = search.query().to_owned();
            return Some(
                trouble::lost(
                    "powerbar-lost",
                    t!("trouble-not-loaded"),
                    Some(reason),
                    move |_, _, cx| again.update(cx, |search, cx| search.ask(&query, cx)),
                    cx,
                )
                .into_any_element(),
            );
        }
        Some(spoken_vacant("powerbar-empty", t!("search-no-matches"), cx).into_any_element())
    }

    /// The row of key hints along the foot of the dropdown.
    /// The Enter hint names what Enter does to the row it would act on, or says it searches
    /// when the cursor is in the field. The Ctrl+Enter hint shows only for a song, since for
    /// anything else Enter already opens it.
    fn hints(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let target = self.target();
        let song = matches!(target, Some(Target::Hit(Hit::Song(_))));
        let enter = match target {
            Some(Target::Hit(Hit::Song(_))) => t!("common-play"),
            Some(Target::Hit(_)) => t!("powerbar-open"),
            Some(Target::Suggestion(_)) | None => t!("search-submit"),
        };
        let hint = |id: &'static str, keystroke: &'static str, label: SharedString| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .child(Kbd::new(keystroke).spoken(id))
                .child(label)
        };

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_4()
            .gap_y_1()
            .px(theme.metrics.pad * 2.)
            .py(theme.metrics.pad)
            .border_t_1()
            .border_color(theme.border)
            .text_size(theme.text(Text::Small))
            .text_color(theme.muted_foreground)
            .child(hint("powerbar-hint-enter", "enter", enter))
            .when(song, |this| {
                this.child(hint(
                    "powerbar-hint-details",
                    "secondary-enter",
                    t!("powerbar-song"),
                ))
            })
            .child(hint("powerbar-hint-close", "escape", t!("common-dismiss")))
    }

    /// The dropdown under the field: suggestions, a heading, the results and the key hints.
    fn dropdown(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let frosted = blurring(cx) && effects();
        let chrome = snapped(theme.metrics.title_bar, window);
        let reach = (window.viewport_size().height - chrome) * REACH;
        let radius = corners(theme.radius);
        let recalling = self.recalling(cx);

        self.cascade.show(
            self.suggestions
                .iter()
                .map(|text| SharedString::from(suggestion_key(text)))
                .chain(self.hits.iter().map(|hit| SharedString::from(hit.key()))),
        );
        let mut rows = self.suggested(window, cx);
        let suggested = rows.len();
        let heading = match (recalling, suggested, self.hits.is_empty()) {
            (true, _, false) => Some(t!("search-recent")),
            (false, 1.., false) => Some(t!("search-top-results")),
            _ => None,
        };
        rows.extend(self.results(window, cx));
        let quiet = self.quiet(cx);
        let empty = rows.is_empty() && quiet.is_none();
        let scroll = self.scroll.clone();

        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .map(|this| match quiet {
                Some(quiet) => this.child(quiet),
                None => this.child(
                    div()
                        .id("powerbar-results")
                        .role(Role::ListBox)
                        .aria_label(match recalling {
                            true => t!("search-recent"),
                            false => t!("search-results"),
                        })
                        .flex()
                        .flex_col()
                        .w_full()
                        .max_h(reach)
                        .p(theme.metrics.pad)
                        .overflow_y_scroll()
                        .track_scroll(&scroll)
                        .children(rows.into_iter().enumerate().flat_map(|(at, row)| {
                            // The heading sits between the suggestions and the results, or
                            // over the history, and scrolls with them.
                            let before = heading.clone().filter(|_| at == suggested).map(|label| {
                                eyebrow(label.clone(), cx)
                                    .id("powerbar-heading")
                                    .role(Role::Heading)
                                    .aria_level(2)
                                    .aria_label(label)
                                    .px(theme.metrics.pad)
                                    .pt(theme.metrics.pad)
                                    .pb(theme.metrics.pad / 2.)
                                    .into_any_element()
                            });
                            before.into_iter().chain(std::iter::once(row))
                        })),
                ),
            })
            // The key hints only make sense with something to act on, so they arrive with the
            // first rows and ride the same growing height.
            .when(self.rows() > 0, |this| this.child(self.hints(cx)));
        let body = self.unfold.wrap(body, empty, window, cx);

        let panel = div()
            .id("powerbar-panel")
            .role(Role::Group)
            .aria_label(t!("powerbar-title"))
            .relative()
            .occlude()
            .w_full()
            .flex()
            .flex_col()
            .rounded(radius)
            .border_1()
            .border_color(theme.border)
            .bg(popover_fill(cx))
            .text_color(theme.popover_foreground)
            .shadow_lg()
            .overflow_hidden()
            // A press in the dropdown must not take the focus off the field, or the dropdown
            // would close before the press became a click.
            .capture_any_mouse_down(|_, window, cx| keep_focus(window, cx))
            .child(body);

        div()
            .relative()
            .w_full()
            .when(frosted, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .backdrop_blur(FROST),
                )
            })
            .child(panel)
            .into_any_element()
    }
}

impl Render for Powerbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        self.narrow = !Chrome::window_room(window).fits(Room::Wide);
        if let Some(field) = self.settings_field(cx) {
            // Settings search has no dropdown: its results replace the page itself.
            return div()
                .id("title-search")
                .role(Role::Search)
                .aria_label(t!("settings-search"))
                .relative()
                .map(|this| shrinking(this, window))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(field)
                .into_any_element();
        }
        if self.narrow {
            return Button::new("title-search-icon")
                .ghost()
                .icon("icons/search.svg")
                .tooltip("common-search")
                .size_8()
                .px_0()
                .hover(move |style| style.bg(theme.sidebar_accent))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PowerbarEvent::Search(String::new()))))
                .into_any_element();
        }

        self.follow_focus(window, cx);
        let width = field_width(window);
        let open = self.open;
        let dropdown = open.then(|| self.dropdown(window, cx));

        div()
            .id("title-search")
            .role(Role::Search)
            .aria_label(t!("powerbar-title"))
            .relative()
            .map(|this| shrinking(this, window))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(open, |this| {
                this.key_context(POWERBAR_CONTEXT)
                    .on_action(cx.listener(Self::select_next))
                    .on_action(cx.listener(Self::select_previous))
                    .on_action(cx.listener(Self::activate))
                    .on_action(cx.listener(Self::details))
                    .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                        cx.stop_propagation();
                        this.close(window, cx);
                    }))
            })
            .child(self.input.clone())
            .when_some(dropdown, |this, dropdown| {
                this.child(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .w_full()
                        .mt(GAP)
                        .child(deferred(
                            anchored()
                                .anchor(Anchor::TopLeft)
                                .child(div().w(width).child(dropdown)),
                        )),
                )
            })
            .into_any_element()
    }
}

/// How wide the title-bar field is when nothing crowds it: `WIDTH`, or half a narrow window.
pub(crate) fn field_width(window: &Window) -> Pixels {
    WIDTH.min(window.viewport_size().width / 2.)
}

/// Sizes the field at its full width and lets it give way, down to `MIN_WIDTH`, to the controls
/// beside it in the title bar.
fn shrinking(field: Stateful<Div>, window: &Window) -> Stateful<Div> {
    let width = field_width(window);
    field.flex_shrink(1.).w(width).min_w(MIN_WIDTH.min(width))
}

/// The key a suggestion row keeps across answers.
fn suggestion_key(text: &str) -> String {
    format!("suggestion/{text}")
}

/// The latest of the search history, as many as the panel lists.
fn recent(cx: &App) -> Vec<Hit> {
    Hit::recent(cx).into_iter().take(MAX_HITS).collect()
}

fn navigate_hit(hit: &Hit, cx: &mut App) {
    match hit {
        Hit::Song(track) => {
            if let Some(id) = &track.id {
                navigate(Destination::Song(SharedString::from(id.clone())), cx);
            }
        }
        Hit::Artist(artist) => {
            if let Some(id) = &artist.id {
                navigate(Destination::Artist(SharedString::from(id.clone())), cx);
            }
        }
        Hit::Album(album) => {
            navigate(Destination::Album(SharedString::from(album.id.clone())), cx);
        }
        Hit::Playlist(list) => {
            navigate(
                Destination::Playlist(SharedString::from(list.id.clone())),
                cx,
            );
        }
    }
}

/// The origin that playing `hit` starts, for every kind but a song, which starts a radio.
fn origin_of(hit: &Hit) -> Option<Origin> {
    match hit {
        Hit::Song(_) => None,
        Hit::Artist(artist) => Some(Origin::artist(artist.id.clone()?).named(artist.name.clone())),
        Hit::Album(album) => Some(Origin::album(album.id.clone()).named(album.name.clone())),
        Hit::Playlist(list) => Some(Origin::playlist(list.id.clone()).named(list.name.clone())),
    }
}

/// What Enter or a click on a row does: a song starts playing with its radio after it, and
/// any other result opens its page. Either way the result moves to the top of the search
/// history.
fn enter_hit(hit: &Hit, playback: &Entity<Playback>, cx: &mut App) {
    hit.remember(cx);
    match hit {
        Hit::Song(track) => playback.update(cx, |playback, cx| playback.play_radio(track, cx)),
        _ => navigate_hit(hit, cx),
    }
}

/// The play button on a result: pauses or resumes what already plays from it, and starts it
/// otherwise. The result moves to the top of the search history.
fn toggle_hit(hit: &Hit, playback: &Entity<Playback>, cx: &mut App) {
    hit.remember(cx);
    playback.update(cx, |playback, cx| match (hit, origin_of(hit)) {
        (Hit::Song(track), _) => {
            let current = track.id.is_some()
                && playback.track().and_then(|playing| playing.id.as_ref()) == track.id.as_ref();
            match current {
                true => playback.toggle_play(cx),
                false => playback.play_radio(track, cx),
            }
        }
        (_, Some(origin)) => playback.toggle_origin(&origin, cx),
        (_, None) => {}
    });
}
