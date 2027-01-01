// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The messages between server and players.

use super::*;

pub(super) static OPEN: OnceLock<ToClient<Open>> = OnceLock::new();
pub(super) static FRAME: OnceLock<ToClient<Frame>> = OnceLock::new();
pub(super) static MONITOR_FRAME: OnceLock<ToClient<protocol::MonitorFrame>> = OnceLock::new();
pub(super) static TURTLE_VIEW: OnceLock<ToClient<protocol::TurtleView>> = OnceLock::new();
pub(super) static INPUT: OnceLock<ToServer<protocol::Inputs>> = OnceLock::new();

pub(crate) fn send_open(host: &mut dyn ServerHost, player: u128, open: &Open) {
    if let (Some(token), Some(p)) = (OPEN.get(), host.player(player)) {
        let _ = token.send(host, p, open);
    }
}
pub(crate) fn send_frame(host: &mut dyn ServerHost, player: u128, frame: &Frame) {
    if let (Some(token), Some(p)) = (FRAME.get(), host.player(player)) {
        let _ = token.send(host, p, frame);
    }
}
pub(crate) fn send_monitor(host: &mut dyn ServerHost, player: mod_api::PlayerRef, frame: &protocol::MonitorFrame) {
    if let Some(token) = MONITOR_FRAME.get() {
        let _ = token.send(host, player, frame);
    }
}
pub(crate) fn send_turtle(host: &mut dyn ServerHost, player: mod_api::PlayerRef, view: &protocol::TurtleView) {
    if let Some(token) = TURTLE_VIEW.get() {
        let _ = token.send(host, player, view);
    }
}
/// Send what the player typed since the last tick, as one payload: the game delivers a mod's payloads
/// about one a tick, so a payload per key fell behind anyone typing at speed.
pub(super) fn flush_input(host: &mut dyn ClientHost) {
    let Some(token) = INPUT.get() else { return };
    let batch: Vec<Input> = {
        let mut outbox = client::OUTBOX.lock().unwrap();
        let n = outbox.len().min(protocol::MAX_INPUTS);
        outbox.drain(..n).collect()
    };
    if !batch.is_empty() {
        let _ = token.send(host, &protocol::Inputs { inputs: batch });
    }
}

/// Every message, and what is done with it where it arrives.
pub(super) fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let open = view.play_to_client_typed::<Open>(PayloadId("mainframe:open".into()), |open, _| {
        let mut t = client::TERMINAL.lock().unwrap();
        t.computer = Some(open.computer.0 as u32);
        t.title = open.title;
        t.frame = None;
        t.uploaded = None;
        t.in_menu = open.menu.0 == 1;
        t.pending_open = !t.in_menu;
        Ok(())
    });
    let frame = view.play_to_client_typed::<Frame>(PayloadId("mainframe:frame".into()), |frame, _| {
        let mut t = client::TERMINAL.lock().unwrap();
        if t.computer == Some(frame.computer.0 as u32) {
            t.frame = Some(frame);
        }
        Ok(())
    });
    let input = view.play_to_server_typed::<protocol::Inputs>(PayloadId("mainframe:inputs".into()), |batch, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let uuid = player.uuid();
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        for input in batch.inputs.iter().take(protocol::MAX_INPUTS) {
            server::input(host, uuid, input);
        }
        Ok(())
    });
    let monitor = view.play_to_client_typed::<protocol::MonitorFrame>(PayloadId("mainframe:monitor".into()), |frame, _| {
        client::monitor_frame(frame);
        Ok(())
    });
    let _ = MONITOR_FRAME.set(monitor);
    let turtle = view.play_to_client_typed::<protocol::TurtleView>(PayloadId("mainframe:turtle".into()), |v, _| {
        client::turtle_view(v);
        Ok(())
    });
    let _ = TURTLE_VIEW.set(turtle);
    let _ = OPEN.set(open);
    let _ = FRAME.set(frame);
    let _ = INPUT.set(input);
}
