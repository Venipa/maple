use gpui::{Context, EventEmitter};

use crate::{Destination, SettingsPage};

pub enum NavigationEvent {
    Moved(Destination),
    /// The page already on show was asked for. Nothing moved, but whatever covers it is in the
    /// way.
    Stayed,
}

pub struct Navigation {
    trail: Vec<Destination>,
    at: usize,
    /// The settings destination last on show, which opening settings again returns to.
    last_settings: Option<Destination>,
    /// The destination outside settings last on show, which "Back to music" returns to.
    last_music: Option<Destination>,
    /// Whether `open_settings` asked for the move being made, and so the latest arrival.
    plain_open: bool,
    plain_next: bool,
}

impl EventEmitter<NavigationEvent> for Navigation {}

impl Navigation {
    pub fn new(start: Destination) -> Self {
        let last_music = Some(start.clone()).filter(|start| !start.in_settings());
        Self {
            trail: vec![start],
            at: 0,
            last_settings: None,
            plain_open: false,
            plain_next: false,
            last_music,
        }
    }

    pub fn current(&self) -> Destination {
        self.trail[self.at].clone()
    }

    pub fn can_go_back(&self) -> bool {
        self.at > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.at + 1 < self.trail.len()
    }

    pub fn go(&mut self, destination: Destination, cx: &mut Context<Self>) {
        if self.current() == destination {
            // settings open over the player, so asking for them again leaves it be
            if !destination.in_settings() {
                cx.emit(NavigationEvent::Stayed);
            }
            return;
        }

        self.trail.truncate(self.at + 1);
        self.trail.push(destination);
        self.at = self.trail.len() - 1;
        self.arrive(cx);
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if !self.can_go_back() {
            return;
        }
        self.at -= 1;
        self.arrive(cx);
    }

    /// Replaces the current page without leaving its stale destination in navigation history.
    pub fn replace(&mut self, destination: Destination, cx: &mut Context<Self>) {
        if self.current() == destination {
            return;
        }
        self.trail[self.at] = destination;
        self.arrive(cx);
    }

    /// Puts `to` wherever the trail holds `from`, for a page whose id changed. The page on show
    /// is the same one, so nothing moves.
    pub fn rename(&mut self, from: &Destination, to: &Destination, cx: &mut Context<Self>) {
        let steps = self.trail.iter_mut().chain(self.last_music.as_mut());
        for step in steps.filter(|step| *step == from) {
            *step = to.clone();
        }
        cx.notify();
    }

    /// Returns from a drill-in to `parent`. Stepping back keeps the trail free of a parent,
    /// drill-in, parent loop when the page before shows the parent's settings tab, which also
    /// puts that tab back where it was scrolled to. Anywhere else the drill-in is replaced so Back
    /// does not reopen it.
    pub fn up(&mut self, parent: Destination, cx: &mut Context<Self>) {
        let tab = |destination: &Destination| destination.settings_page().map(SettingsPage::tab);
        let before = self.at.checked_sub(1).map(|at| &self.trail[at]);
        match before.is_some_and(|before| {
            *before == parent || (tab(before).is_some() && tab(before) == tab(&parent))
        }) {
            true => self.back(cx),
            false => self.replace(parent, cx),
        }
    }

    /// Opens settings on the destination last shown there, or on General the first time.
    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        let destination = self
            .last_settings
            .clone()
            .unwrap_or_else(|| Destination::Settings(crate::SettingsTab::Account.lead()));
        self.plain_next = true;
        self.go(destination, cx);
        self.plain_next = false;
    }

    /// Whether the latest arrival was a plain `open_settings`, with no page asked for.
    pub fn opened_plain(&self) -> bool {
        self.plain_open
    }

    /// Leaves settings for the destination last shown outside them, or Home when there was none.
    pub fn leave_settings(&mut self, cx: &mut Context<Self>) {
        let destination = self.last_music.clone().unwrap_or(Destination::Home);
        let before = self.at.checked_sub(1).map(|at| &self.trail[at]);
        match before == Some(&destination) {
            true => self.back(cx),
            false => self.go(destination, cx),
        }
    }

    pub fn forward(&mut self, cx: &mut Context<Self>) {
        if !self.can_go_forward() {
            return;
        }
        self.at += 1;
        self.arrive(cx);
    }

    fn arrive(&mut self, cx: &mut Context<Self>) {
        let current = self.current();
        self.plain_open = std::mem::take(&mut self.plain_next);
        match current.in_settings() {
            true => self.last_settings = Some(current),
            false => self.last_music = Some(current),
        }
        cx.emit(NavigationEvent::Moved(self.current()));
        cx.notify();
    }
}
