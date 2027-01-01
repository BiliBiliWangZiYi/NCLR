use crate::config;
use crate::engine as vc;
use mod_api::text::{Text, TextClick, TextHover, TextStyle};
use mod_api::{
    ClientHost, ConfigKind, Corner, DrawContext, Flow, GuiDraw, Hooks, Identifier, KeyRegistration,
    Registrar, RegistrationContext, ServerboundPlayPacket,
};

#[allow(dead_code)]
#[derive(Default)]
pub struct VoiceChat;

#[mod_api::horizon_mod]
impl Hooks for VoiceChat {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for (name, what, default) in vc::HOTKEYS {
            r.register_key_mapping(KeyRegistration::new(name, default).label(what));
        }
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientSetupEvent) {
        vc::audio::install_native_backend();
        for (code, entries) in vc::i18n::game_translations() {
            host.set_translations(code, &entries);
        }
    }

    fn register_configs(
        &self,
        _: mod_api::HostSide,
        event: &mut mod_api::RegisterConfigsEvent<'_>,
    ) {
        event.configs.push(config::declaration());
    }

    fn config_loading(&self, _: mod_api::HostSide, event: &mut mod_api::ConfigLoadingEvent<'_>) {
        if event.config.mod_id == vc::ID && event.config.kind == ConfigKind::Client {
            config::load(&event.config.text);
        }
    }

    fn config_reloading(
        &self,
        _: mod_api::HostSide,
        event: &mut mod_api::ConfigReloadingEvent<'_>,
    ) {
        if event.config.mod_id == vc::ID && event.config.kind == ConfigKind::Client {
            config::reload(&event.config.text);
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPreEvent) {
        if let Some(language) = host.client_session().client_language() {
            vc::set_language(&language);
        }
        let server = host
            .on(vc::ID)
            .then(|| host.client_session().client_server())
            .flatten();
        let Some(server) = server else {
            vc::tick(None, &|_| None);
            config::save(host);
            return;
        };
        vc::key(vc::Key::PushToTalk, host.is_down(vc::ID, vc::KEY_PTT));
        vc::key(vc::Key::Whisper, host.is_down(vc::ID, vc::KEY_WHISPER));
        if host.consume_click(vc::ID, vc::KEY_MUTE) {
            vc::key(vc::Key::Mute, true);
        }
        if host.consume_click(vc::ID, vc::KEY_DISABLE) {
            vc::key(vc::Key::Disable, true);
        }
        for (name, action) in [
            (vc::KEY_SETTINGS, vc::Key::Settings),
            (vc::KEY_GROUPS, vc::Key::Groups),
            (vc::KEY_VOLUMES, vc::Key::Volumes),
            (vc::KEY_HUD, vc::Key::ToggleHud),
        ] {
            if host.consume_click(vc::ID, name) {
                vc::key(action, true);
            }
        }
        if host.consume_click(vc::ID, vc::KEY_MENU) {
            let key = host
                .mod_key(vc::ID, vc::KEY_MENU)
                .map(|(key, _)| key)
                .unwrap_or_else(|| vc::DEFAULT_MENU.to_owned());
            vc::menu_open(vc::key_char(&key));
            if !host.mod_screen_open(vc::ID) {
                vc::menu_sync(false);
            }
        }
        if vc::menu_take_close() {
            host.mod_screen_close(vc::ID);
        }
        vc::menu_sync(host.mod_screen() == Some(vc::ID));
        if vc::take_ui_click() {
            host.play_local_sound(&mod_api::SoundPlay::ui("minecraft:ui.button.click"), 0);
        }
        let listener = local_listener(host);
        let address = server.address.unwrap_or_else(|| "local".to_owned());
        let world = vc::World {
            address: &address,
            listener,
            players: player_positions(host, listener),
            redirect: direct_redirect,
        };
        let done = vc::tick(Some(world), &config::get);
        for (channel, data) in done.payloads {
            send_custom_payload(host, &channel, &data);
        }
        for command in done.commands {
            let line = if command.starts_with('/') {
                command
            } else {
                format!("/{command}")
            };
            if let Err(error) = host.send_chat(&line) {
                eprintln!("voice_chat: sending command failed: {error}");
            }
        }
        for notice in done.chat {
            if let Err(error) = host.chat_line(chat_notice(notice)) {
                eprintln!("voice_chat: chat notice failed: {error}");
            }
        }
        config::save(host);
    }

    fn client_disconnecting(
        &self,
        host: &dyn ClientHost,
        _: &mut mod_api::ClientDisconnectingEvent,
    ) {
        vc::tick(None, &|_| None);
        config::save(host);
    }

    fn client_stopping(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientStoppingEvent) {
        vc::tick(None, &|_| None);
        config::save(host);
    }

    fn client_packet(&self, _: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
        if let Some(payload) = &event.packet.custom_payload {
            vc::payload(&payload.channel, &payload.data);
        }
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut mod_api::RenderGuiPostEvent<'_>) {
        if host.on(vc::ID) {
            draw_hud(host, &mut *event.draw, event.corners);
        }
    }

    fn client_chat_received(
        &self,
        _: &mut dyn ClientHost,
        event: &mut mod_api::ClientChatReceivedEvent<'_>,
    ) -> Flow {
        localize_server_chat(event.message);
        Flow::Continue
    }

    fn screen_render_post(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenRenderPostEvent<'_>,
    ) {
        if host.mod_screen() != Some(vc::ID) {
            return;
        }
        let hotkeys = vc::HOTKEYS
            .iter()
            .map(|(name, what, default)| {
                let key = host
                    .mod_key(vc::ID, name)
                    .map(|(key, _)| key)
                    .unwrap_or_else(|| default.to_string());
                (what.to_string(), vc::key_label(&key))
            })
            .collect();
        let size = event.draw.size();
        let mouse = event.screen.mouse;
        let commands = {
            let measure = |text: &str| event.draw.text_width(text);
            vc::menu_draw(size, mouse, &measure, hotkeys)
        };
        for command in commands {
            match command {
                vc::ui::Draw::Fill(rect, argb) => event.draw.fill(rect, argb),
                vc::ui::Draw::Label(text, at, rgb, shadow) => {
                    event.draw.text(&text, at, rgb | 0xFF00_0000, shadow);
                }
                vc::ui::Draw::Sprite { name, src, dst } => {
                    event.draw.sprite(&name, src, dst, None);
                }
                vc::ui::Draw::PlayerFace { uuid, dst } => {
                    let _ = event.draw.gui_paint(&[GuiDraw::PlayerFace {
                        uuid,
                        x: dst[0].round() as i32,
                        y: dst[1].round() as i32,
                        size: dst[2].round() as i32,
                        hat: true,
                        flip: false,
                        color: 0xFFFF_FFFF,
                    }]);
                }
            }
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(vc::ID) {
            return Flow::Continue;
        }
        if event.button == 0 {
            vc::menu_click(event.screen.mouse);
            config::save(host);
        }
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(vc::ID) {
            return Flow::Continue;
        }
        if event.button == 0 {
            vc::menu_release();
            config::save(host);
        }
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(vc::ID) {
            return Flow::Continue;
        }
        if event.button == 0 {
            vc::menu_drag(event.screen.mouse);
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(vc::ID) {
            return Flow::Continue;
        }
        vc::menu_scroll(event.scroll[1]);
        Flow::Cancel
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(vc::ID) {
            return Flow::Continue;
        }
        let menu = host
            .mod_key(vc::ID, vc::KEY_MENU)
            .map(|(key, _)| key)
            .unwrap_or_else(|| vc::DEFAULT_MENU.to_owned());
        vc::menu_key(event.key, event.modifiers & 1 != 0, &menu);
        config::save(host);
        Flow::Cancel
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(vc::ID) {
            return Flow::Continue;
        }
        vc::menu_char(event.c);
        Flow::Cancel
    }
}

fn direct_redirect(host: &str, port: u16) -> (String, u16) {
    (host.to_owned(), port)
}

fn local_listener(host: &dyn ClientHost) -> Option<vc::mix::Listener> {
    let entity = host.local_player()?.entity();
    let position = entity.position(host)?;
    let rotation = entity.rotation(host)?;
    Some(vc::mix::Listener {
        eye: [position[0], position[1] + vc::EYE_HEIGHT, position[2]],
        yaw: rotation[0],
    })
}

fn player_positions(
    host: &dyn ClientHost,
    listener: Option<vc::mix::Listener>,
) -> Vec<(u128, [f64; 3])> {
    let Some(listener) = listener else {
        return Vec::new();
    };
    let Some(level) = host.client_session().client_level() else {
        return Vec::new();
    };
    let eye = listener.eye;
    let Some(entities) = level.entities_in(
        host,
        [eye[0] - 512.0, -1024.0, eye[2] - 512.0],
        [eye[0] + 512.0, 2048.0, eye[2] + 512.0],
    ) else {
        return Vec::new();
    };
    let own = host.local_player().map(|player| player.uuid());
    entities
        .into_iter()
        .filter_map(|entity| {
            let kind = entity.kind(host)?;
            if kind.id(host) != "minecraft:player" {
                return None;
            }
            let uuid = entity.known_uuid(host)?;
            if Some(uuid) == own {
                return None;
            }
            let position = entity.position(host)?;
            Some((
                uuid,
                [position[0], position[1] + vc::EYE_HEIGHT, position[2]],
            ))
        })
        .collect()
}

fn write_varint(mut value: usize, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7F) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn send_custom_payload(host: &mut dyn ClientHost, channel: &str, data: &[u8]) {
    let mut body = Vec::with_capacity(channel.len() + data.len() + 5);
    write_varint(channel.len(), &mut body);
    body.extend_from_slice(channel.as_bytes());
    body.extend_from_slice(data);
    let packet = ServerboundPlayPacket::new(
        Identifier::parse("minecraft:custom_payload").expect("valid packet identifier"),
        body,
    );
    if let Err(error) = host.send_packet(packet) {
        eprintln!("voice_chat: sending {channel} failed: {error:?}");
    }
}

fn chat_notice(notice: vc::ChatNotice) -> Text {
    let mut line = Text::literal(notice.before);
    if let Some(path) = notice.link.as_ref() {
        let mut style = TextStyle::default();
        style.color = Some("#55FF55".to_owned());
        style.click = Some(TextClick::CopyToClipboard(path.clone()));
        let hover_text: fn(Box<Text>) -> TextHover = TextHover::Text;
        style.hover = Some(hover_text(Box::new(Text::literal(path.clone()))));
        line = line.append(Text::literal(format!("[{path}]")).with_style(style));
    }
    line.append(Text::literal(notice.after))
}

fn sprite_available(host: &dyn ClientHost, name: &str) -> bool {
    Identifier::parse(name).is_ok_and(|id| host.gui_sprite(&id).is_some())
}

fn draw_status_line(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    corners: &mut mod_api::Corners,
    corner: Corner,
    line: &vc::Line,
) {
    let icon = line.icon.filter(|&name| sprite_available(host, name));
    let icon_w = if icon.is_some() { 12.0 } else { 0.0 };
    let w = icon_w + draw.text_width(&line.text) + 4.0;
    let (x, y) = corners.place(corner, w, 12.0);
    draw.fill([x, y, w, 12.0], 0x9000_0000);
    if let Some(name) = icon {
        draw.sprite(
            name,
            [0.0, 0.0, 16.0, 16.0],
            [x + 1.0, y + 1.0, 10.0, 10.0],
            None,
        );
    }
    draw.text(
        &line.text,
        [x + icon_w + 2.0, y + 2.0],
        line.rgb | 0xFF00_0000,
        true,
    );
}

fn draw_head(
    draw: &mut dyn DrawContext,
    corners: &mut mod_api::Corners,
    head: &vc::Head,
    mute_badge: bool,
) {
    let name_w = draw.text_width(&head.name);
    let w = name_w + 24.0;
    let (x, y) = corners.place(Corner::TopLeft, w, 16.0);
    draw.fill([x, y, w, 16.0], 0x7000_0000);
    let _ = draw.gui_paint(&[GuiDraw::PlayerFace {
        uuid: head.uuid,
        x: (x + 1.0) as i32,
        y: (y + 1.0) as i32,
        size: 14,
        hat: true,
        flip: false,
        color: 0xFFFF_FFFF,
    }]);
    if !head.talking {
        draw.fill([x + 1.0, y + 1.0, 14.0, 14.0], 0x4000_0000);
    }
    let frame = if head.talking {
        0xFFFF_FFFF
    } else {
        0x70AA_AAAA
    };
    draw.fill([x, y, 16.0, 1.0], frame);
    draw.fill([x, y + 15.0, 16.0, 1.0], frame);
    draw.fill([x, y + 1.0, 1.0, 14.0], frame);
    draw.fill([x + 15.0, y + 1.0, 1.0, 14.0], frame);
    if head.muted && mute_badge {
        draw.fill([x + 8.0, y + 8.0, 8.0, 8.0], 0xB010_1014);
        draw.sprite(
            "voice_chat:gui/icon_mute",
            [0.0, 0.0, 16.0, 16.0],
            [x + 8.0, y + 8.0, 8.0, 8.0],
            None,
        );
    }
    draw.text(
        &head.name,
        [x + 20.0, y + 4.0],
        if head.talking {
            0xFFFF_FFFF
        } else {
            0xFFAA_AAAA
        },
        true,
    );
}

fn draw_hud(host: &dyn ClientHost, draw: &mut dyn DrawContext, corners: &mut mod_api::Corners) {
    if host.native_corner_shown(Corner::TopLeft) {
        if let Some(group) = vc::hud_group() {
            draw_status_line(host, draw, corners, Corner::TopLeft, &group);
        }
        let mute_badge = sprite_available(host, "voice_chat:gui/icon_mute");
        let max_heads = (draw.size()[1] / 32.0).floor().max(3.0) as usize;
        for head in vc::hud_heads(max_heads) {
            draw_head(draw, corners, &head, mute_badge);
        }
    }
    if host.native_corner_shown(Corner::BottomLeft) {
        for line in vc::hud() {
            draw_status_line(host, draw, corners, Corner::BottomLeft, &line);
        }
    }
}

pub(crate) fn localize_server_chat(text: &mut mod_api::text::Text) {
    use mod_api::text::{TextContent, TextHover, TextObject};
    match &mut text.content {
        TextContent::Translatable {
            key,
            fallback,
            arguments,
        } => {
            let template = vc::i18n::server_chat(key);
            if let Some(template) = template {
                *fallback = Some(template.to_owned());
            }
            for argument in arguments {
                localize_server_chat(argument);
            }
        }
        TextContent::Selector {
            separator: Some(separator),
            ..
        }
        | TextContent::Nbt {
            separator: Some(separator),
            ..
        } => localize_server_chat(separator),
        TextContent::Object(
            TextObject::Player {
                fallback: Some(fallback),
                ..
            }
            | TextObject::Atlas {
                fallback: Some(fallback),
                ..
            },
        ) => localize_server_chat(fallback),
        _ => {}
    }
    for child in &mut text.children {
        localize_server_chat(child);
    }
    if let Some(TextHover::Text(hover, ..)) = &mut text.style.hover {
        localize_server_chat(hover);
    }
    if let Some(TextHover::Entity {
        name: Some(name), ..
    }) = &mut text.style.hover
    {
        localize_server_chat(name);
    }
}
