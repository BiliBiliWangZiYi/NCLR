//! Port of upstream `ScreenState`, `Page` and `PageSnapshot` (`Library.kt`).

use crate::music::model::Playlist;
use crate::music::model::MusicSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Recommend,
    Charts,
    Playlist,
    Search,
    Queue,
    Party,
    Settings,
    Artist,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArtistRef {
    pub source: MusicSource,
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct PageSnapshot {
    pub page: Page,
    pub opened: Option<Playlist>,
    pub back_page: Option<Page>,
    pub artist: Option<ArtistRef>,
    pub last_query: String,
    pub library_mode: bool,
}

/// Persistent navigation state that survives closing and reopening the music window.
#[derive(Debug, Clone)]
pub struct ScreenState {
    pub page: Page,
    pub settings_tab: usize,
    pub settings_back: Page,
    pub back_page: Option<Page>,
    pub opened: Option<Playlist>,
    pub library_mode: bool,
    pub last_library: Option<Playlist>,
    /// 0 = created by me, 1 = collected, 2 = saved albums.
    pub library_tab: usize,
    pub now_playing: bool,
    pub cover_view: bool,
    pub last_query: String,
    pub artist: Option<ArtistRef>,
    pub trail: Vec<PageSnapshot>,
}

impl Default for ScreenState {
    fn default() -> Self {
        Self {
            page: Page::Home,
            settings_tab: 0,
            settings_back: Page::Home,
            back_page: None,
            opened: None,
            library_mode: false,
            last_library: None,
            library_tab: 0,
            now_playing: false,
            cover_view: false,
            last_query: String::new(),
            artist: None,
            trail: Vec::new(),
        }
    }
}

impl ScreenState {
    pub fn snapshot(&self) -> PageSnapshot {
        PageSnapshot {
            page: self.page,
            opened: self.opened.clone(),
            back_page: self.back_page,
            artist: self.artist.clone(),
            last_query: self.last_query.clone(),
            library_mode: self.library_mode,
        }
    }

    pub fn apply_snapshot(&mut self, s: &PageSnapshot) {
        self.page = s.page;
        self.opened = s.opened.clone();
        self.back_page = s.back_page;
        self.artist = s.artist.clone();
        self.last_query = s.last_query.clone();
        self.library_mode = s.library_mode;
    }

    pub fn push_trail(&mut self) {
        self.trail.push(self.snapshot());
        if self.trail.len() > 20 {
            self.trail.remove(0);
        }
    }

    pub fn reset_navigation(&mut self, target: Page) {
        self.page = target;
        self.library_mode = false;
        self.back_page = None;
        self.trail.clear();
        self.artist = None;
    }

    pub fn go_back(&mut self) -> bool {
        if let Some(prev) = self.trail.pop() {
            self.apply_snapshot(&prev);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trail_keeps_twenty_entries_and_pops_in_order() {
        let mut s = ScreenState::default();
        for _ in 0..25 {
            s.push_trail();
        }
        assert_eq!(s.trail.len(), 20);
        s.page = Page::Artist;
        assert!(s.go_back());
        assert_eq!(s.page, Page::Home);
    }
}
