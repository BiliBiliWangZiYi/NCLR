//! A deliberately empty client mod for release checks.
//!
//! It subscribes to nothing and has no behaviour: the production loader must
//! still link it against the shipped standard library, accept its API layout
//! and run its initialization path.
use mod_api::Hooks;

#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {}

// Compile the new guest signatures without starting a connection or audio during release smoke.
#[allow(dead_code)]
fn check_media_surface(host: &mut dyn mod_api::ClientHost, url: String) {
    if let Ok(id) = host.http_start(&mod_api::HttpRequest::get(url.clone())) {
        let _: mod_api::HttpState = host.http_poll(id);
        let _: bool = host.http_cancel(id);
    }
    let _: Option<Vec<u8>> = host.media_nonce();
    let _: u32 = host.media_local_minutes();
    let stream: u64 = host.audio_open(url);
    let _: Option<mod_api::AudioStatus> = host.audio_poll(stream);
    let _: Option<mod_api::AudioAnalysis> = host.audio_analyze(stream);
    let _: bool = host.audio_seek(stream, 0);
    let _: bool = host.audio_pause(stream, true);
    host.audio_volume(stream, 1.0);
    host.audio_stop(stream);
}
