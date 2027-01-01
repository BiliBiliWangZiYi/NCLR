//! Typed UI actions registered during immediate-mode drawing and executed on click/drop.

use crate::app_event::QrLoginKind;
use crate::music::model::{AudioQuality, Playlist, Track};
use crate::music::model::MusicSource;
use crate::network::server_music::SharedAccountInfo;
use crate::network::protocol::MessageTrack;

use super::nav::{ArtistRef, Page};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerTab {
    Queue,
    Request,
    History,
    Accounts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupKind {
    Tune,
    Eq,
    Add,
    Quality,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldId {
    TopSearch,
    TracksFilter,
    RailFilter,
    ServerSearch,
    SettingsEdit,
    ColorHexEdit,
}

#[derive(Debug, Clone)]
pub enum TrackMenuOp {
    Play,
    PlayNext,
    AddToQueue,
    GoToAlbum,
    AddToPlaylistStage,
    AddToPlaylist(Playlist),
    CopyLink,
}

#[derive(Debug, Clone)]
pub enum Action {
    None,
    CloseScreen,
    GoPage(Page),
    GoBack,
    OpenSettings,
    OpenLibrary,
    ToggleMute,
    OpenSettingsTab(usize),
    SetSource(MusicSource),
    ToggleSourceMenu,
    ToggleLoginSourceTab(MusicSource),
    StartQrLogin(QrLoginKind),
    CancelQrLogin,
    LogoutSource(MusicSource),
    ClosePopups,
    FocusField(FieldId),
    BlurFields,
    SubmitSearch,
    SubmitServerSearch,
    OpenLogin,
    CloseLogin,
    OpenPlaylist { playlist: Playlist, from_library: bool, back_page: Page },
    OpenLibraryTab(usize),
    OpenArtist(ArtistRef),
    RetryArtist,
    ToggleCoverView,
    PlayTracks { tracks: Vec<Track>, index: usize },
    ShuffleTracks { tracks: Vec<Track> },
    PlayIndex(usize),
    TogglePause,
    NextTrack,
    PrevTrack,
    ToggleShuffle,
    ToggleRepeatOne,
    ToggleNormalize,
    CycleQuality,
    SelectQuality(AudioQuality),
    CyclePlayMode,
    ToggleNowPlaying,
    TogglePopup(PopupKind),
    ToggleLike(Track),
    PlayFilteredIndex(usize),
    PlayTracksFrom { tracks: Vec<Track>, index: usize },
    LocateCurrent,
    ClearTracksFilter,
    CoverflowFocus(i32),
    SelectSettingsFont(String),
    ServerHistoryRefresh,
    OpenAlbumFromArtist { playlist: Playlist, artist: ArtistRef },
    CheckUpdatesNow,
    CopyRepoLink,
    ApplyColorFromDialog,
    PresetColorFromDialog(u32),
    SeekToMs(i64),
    ToggleDiscMode,
    AddToQueueTrack(Track),
    AddTrackToPlaylist { track: Track, playlist: Playlist },
    RefreshAddTargets,
    OpenTrackMenu { track: Track, in_queue: bool, can_album: bool },
    TrackMenuStage(usize),
    TrackMenuOp(TrackMenuOp),
    TrackMenuScroll(i32),
    CloseTrackMenu,
    SetSpeed(f32),
    SetSemitones(f32),
    ToggleLinkedSpeed,
    ResetTuning,
    ToggleEq,
    ApplyEqPreset(usize),
    ResetEq,
    ServerJoin,
    ServerLeave,
    ServerTab(ServerTab),
    ServerQueuePage(i64),
    ServerHistoryPage(i64),
    ServerSearchPage(i64),
    ServerSelectSearchSource(MusicSource),
    ServerVote,
    ServerTogglePause,
    ServerNext,
    ServerWithdraw(String),
    ServerRequestTrack(MessageTrack),
    ServerRequestNativeTrack(Track),
    ServerPlayPersonal { tracks: Vec<Track>, index: usize },
    ServerConfirmRequest,
    ServerCancelRequest,
    ServerConfirmPersonal,
    ServerCancelPersonal,
    ServerCloseLogin,
    ServerShareAccount(SharedAccountInfo),
    ServerWithdrawAccount(SharedAccountInfo),
    SettingToggle { module: &'static str, key: &'static str },
    SettingChoice { module: &'static str, key: &'static str, value: i32 },
    SettingSliderStep { module: &'static str, key: &'static str, delta: f32 },
    OpenColorPicker { module: &'static str, key: &'static str },
    CloseColorPicker,
    ApplyColorPreset { module: &'static str, key: &'static str, rgb: u32 },
    StartKeyBind { module: &'static str, key: &'static str },
    ClearKeyBind { module: &'static str, key: &'static str },
    ToggleModule { name: &'static str },
    RefreshLibrary,
    LoadPlaylistTracks(i64),
    LoadRecommend,
    LoadCharts,
    LoadAlbums(bool),
    SetLanguageZh(bool),
    OpenPlaylistWallFromHome,
    PlayLikedSongs,
}

/// Kind of continuous drag in progress (sliders, window move/resize, seek, scrollbars).
#[derive(Debug, Clone)]
pub enum DragState {
    None,
    WindowMove { start_mx: f32, start_my: f32, orig: super::geom::Rect },
    WindowResize { edges: u8, start_mx: f32, start_my: f32, orig: super::geom::Rect },
    Seek { player_bar: bool, track: super::geom::Rect },
    HomeSeek { track: super::geom::Rect },
    Volume { track: super::geom::Rect },
    EqBand { band: usize, track: super::geom::Rect },
    TuneSpeed { track: super::geom::Rect },
    TuneSemitones { track: super::geom::Rect },
    SettingSlider { module: &'static str, key: &'static str, track: super::geom::Rect },
    ColorChannel(u8),
    Scroll { key: String, track: super::geom::Rect, view_h: f32, content_h: f32 },
}

pub const EDGE_LEFT: u8 = 1;
pub const EDGE_RIGHT: u8 = 2;
pub const EDGE_TOP: u8 = 4;
pub const EDGE_BOTTOM: u8 = 8;

