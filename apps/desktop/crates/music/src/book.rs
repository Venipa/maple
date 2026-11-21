use serde::{Deserialize, Serialize};

use crate::StoredAccount;

/// The accounts one provider keeps signed in, one of them active, beside whether the user
/// chose to listen as a guest instead. `T` is what the provider needs to open an account, such
/// as its cookies. A guest is not an account: it only stands in while none is active.
#[derive(Debug, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub(crate) struct Book<T> {
    #[serde(default)]
    active: Option<String>,
    #[serde(default)]
    guest: bool,
    #[serde(default = "Vec::new")]
    accounts: Vec<Entry<T>>,
}

/// One stored account: what the account page shows of it, and what opens it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Entry<T> {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The last answer to whether the account has the paid tier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premium: Option<bool>,
    pub data: T,
}

impl<T> Default for Book<T> {
    fn default() -> Self {
        Self {
            active: None,
            guest: false,
            accounts: Vec::new(),
        }
    }
}

impl<T> Book<T> {
    /// Stores `entry` and makes it the active account, replacing a stored one with its id in
    /// place. A sign-in replaces a guest session.
    pub fn add(&mut self, mut entry: Entry<T>) {
        self.guest = false;
        self.active = Some(entry.id.clone());
        match self.accounts.iter_mut().find(|kept| kept.id == entry.id) {
            Some(kept) => {
                entry.premium = entry.premium.or(kept.premium);
                *kept = entry;
            }
            None => self.accounts.push(entry),
        }
    }

    /// The active account, if one is.
    pub fn active(&self) -> Option<&Entry<T>> {
        let id = self.active.as_deref()?;
        self.accounts.iter().find(|entry| entry.id == id)
    }

    /// Makes `id` the active account. False when no account has that id or it already is.
    pub fn switch(&mut self, id: &str) -> bool {
        if self.active.as_deref() == Some(id) || !self.accounts.iter().any(|e| e.id == id) {
            return false;
        }
        self.active = Some(id.to_owned());
        self.guest = false;
        true
    }

    /// Forgets `id`. When it was the active account, the one stored after it takes over, or
    /// the one before it when it was the last; with nothing left nothing is active.
    pub fn remove(&mut self, id: &str) -> Option<Entry<T>> {
        let at = self.accounts.iter().position(|entry| entry.id == id)?;
        let removed = self.accounts.remove(at);
        if self.active.as_deref() == Some(id) {
            self.active = self
                .accounts
                .get(at)
                .or_else(|| self.accounts.last())
                .map(|entry| entry.id.clone());
        }
        Some(removed)
    }

    /// Lets go of the active account for a guest session, keeping every account stored.
    pub fn go_guest(&mut self) {
        self.active = None;
        self.guest = true;
    }

    /// Whether a guest session is what the next launch opens.
    pub fn guest(&self) -> bool {
        self.guest && self.active().is_none()
    }

    /// Takes the name and picture the provider answers with now for `id`.
    pub fn refresh(&mut self, id: &str, name: &str, avatar: Option<String>) {
        if let Some(entry) = self.accounts.iter_mut().find(|entry| entry.id == id) {
            entry.name = name.to_owned();
            entry.avatar = avatar;
        }
    }

    /// Remembers the Premium answer for `id`. False when it changed nothing.
    pub fn set_premium(&mut self, id: &str, premium: bool) -> bool {
        match self.accounts.iter_mut().find(|entry| entry.id == id) {
            Some(entry) if entry.premium != Some(premium) => {
                entry.premium = Some(premium);
                true
            }
            _ => false,
        }
    }

    /// Every account for the account page: the active one first, then the others in the
    /// order they were added.
    pub fn listed(&self) -> Vec<StoredAccount> {
        let active = self.active().map(|entry| entry.id.as_str());
        let mut listed: Vec<StoredAccount> = self
            .accounts
            .iter()
            .map(|entry| StoredAccount {
                id: entry.id.clone(),
                name: entry.name.clone(),
                detail: entry.detail.clone(),
                avatar: entry.avatar.clone(),
                channel: entry.channel.clone(),
                active: Some(entry.id.as_str()) == active,
                premium: entry.premium,
            })
            .collect();
        // a stable sort keeps the others in the order they were added
        listed.sort_by_key(|account| !account.active);
        listed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> Entry<()> {
        Entry {
            id: id.to_owned(),
            name: id.to_uppercase(),
            detail: None,
            avatar: None,
            channel: None,
            premium: None,
            data: (),
        }
    }

    fn ids(book: &Book<()>) -> Vec<String> {
        book.listed()
            .into_iter()
            .map(|account| account.id)
            .collect()
    }

    #[test]
    fn lists_the_active_account_first_and_the_others_in_order() {
        let mut book = Book::default();
        book.add(entry("a"));
        book.add(entry("b"));
        book.add(entry("c"));
        assert_eq!(ids(&book), ["c", "a", "b"]);
        assert!(book.switch("a"));
        assert_eq!(ids(&book), ["a", "b", "c"]);
        assert!(book.listed()[0].active);
        assert!(!book.listed()[1].active);
    }

    #[test]
    fn switching_to_the_active_or_an_unknown_account_changes_nothing() {
        let mut book = Book::default();
        book.add(entry("a"));
        assert!(!book.switch("a"));
        assert!(!book.switch("zzz"));
        assert_eq!(book.active().unwrap().id, "a");
    }

    #[test]
    fn adding_a_known_account_replaces_it_in_place() {
        let mut book = Book::default();
        book.add(entry("a"));
        book.add(entry("b"));
        book.set_premium("a", true);
        book.add(entry("a"));
        assert_eq!(ids(&book), ["a", "b"]);
        // a fresh sign-in has no answer yet, so the cached one stays
        assert_eq!(book.listed()[0].premium, Some(true));
    }

    #[test]
    fn removing_the_active_account_hands_over_to_the_next_one() {
        let mut book = Book::default();
        for id in ["a", "b", "c"] {
            book.add(entry(id));
        }
        book.switch("b");
        book.remove("b");
        assert_eq!(book.active().unwrap().id, "c");
        book.remove("c");
        assert_eq!(book.active().unwrap().id, "a");
        book.remove("a");
        assert!(book.active().is_none());
        assert!(book.listed().is_empty());
    }

    #[test]
    fn removing_another_account_keeps_the_active_one() {
        let mut book = Book::default();
        book.add(entry("a"));
        book.add(entry("b"));
        book.remove("a");
        assert_eq!(book.active().unwrap().id, "b");
    }

    #[test]
    fn a_guest_session_keeps_the_accounts_and_a_sign_in_replaces_it() {
        let mut book = Book::default();
        book.add(entry("a"));
        book.go_guest();
        assert!(book.guest());
        assert!(book.active().is_none());
        assert!(book.listed().iter().all(|account| !account.active));
        assert!(book.switch("a"));
        assert!(!book.guest());
        book.go_guest();
        book.add(entry("b"));
        assert!(!book.guest());
        assert_eq!(book.active().unwrap().id, "b");
    }

    #[test]
    fn premium_is_kept_per_account() {
        let mut book = Book::default();
        book.add(entry("a"));
        book.add(entry("b"));
        assert!(book.set_premium("a", true));
        assert!(!book.set_premium("a", true));
        assert!(book.set_premium("b", false));
        assert!(!book.set_premium("gone", true));
        let listed = book.listed();
        assert_eq!(
            listed
                .iter()
                .map(|a| (a.id.as_str(), a.premium))
                .collect::<Vec<_>>(),
            [("b", Some(false)), ("a", Some(true))]
        );
    }

    #[test]
    fn survives_a_round_trip_through_json() {
        let mut book: Book<String> = Book::default();
        book.add(Entry {
            id: "a".into(),
            name: "A".into(),
            detail: Some("@a".into()),
            avatar: None,
            channel: Some("page".into()),
            premium: Some(true),
            data: "cookie".to_owned(),
        });
        let json = serde_json::to_string(&book).unwrap();
        let back: Book<String> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.listed(), book.listed());
        assert_eq!(back.active().unwrap().data, "cookie");
    }
}
