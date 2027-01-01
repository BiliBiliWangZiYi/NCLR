use super::widgets::*;
use super::*;

fn view() -> View {
    View {
        status: ("Connected".into(), 0x55FF55),
        settings: Settings::default(),
        level_db: -30.0,
        speech: 0.0,
        mic_test: false,
        speaker_test: false,
        connected: true,
        recording_allowed: false,
        recording: None,
        can_invite: false,
        invite_players: Vec::new(),
        groups_enabled: true,
        groups: vec![
            GroupRow {
                id: 1,
                name: "Builders".into(),
                has_password: false,
                members: vec!["Alex".into()],
                ours: false,
            },
            GroupRow {
                id: 2,
                name: "Secret".into(),
                has_password: true,
                members: vec![],
                ours: false,
            },
        ],
        hotkeys: vec![
            ("voice_chat.hk_menu".into(), "V".into()),
            ("voice_chat.hk_ptt".into(), "Caps Lock".into()),
            ("voice_chat.hk_whisper".into(), "not bound".into()),
            ("voice_chat.hk_mute".into(), "J".into()),
            ("voice_chat.hk_disable".into(), "K".into()),
            ("voice_chat.hk_settings".into(), "F6".into()),
            ("voice_chat.hk_groups".into(), "F7".into()),
            ("voice_chat.hk_volumes".into(), "F8".into()),
            ("voice_chat.hk_hud".into(), "F9".into()),
        ],
        devices: (vec!["USB Mic".into()], vec!["HDMI Out".into()]),
        volume_sources: vec![
            VolumeRow {
                uuid: 10,
                category: None,
                name: "Alex".into(),
                description: None,
                icon: None,
                head: true,
                indented: false,
                volume: 100,
                speaking: true,
                activity: 4,
                distance: Some(3.0),
            },
            VolumeRow {
                uuid: 11,
                category: None,
                name: "Audio player · 000000ff".into(),
                description: None,
                icon: None,
                head: false,
                indented: false,
                volume: 70,
                speaking: false,
                activity: 0,
                distance: None,
            },
        ],
    }
}

fn texts(draws: &[Draw]) -> Vec<String> {
    draws
        .iter()
        .filter_map(|d| {
            if let Draw::Label(t, ..) = d {
                Some(t.clone())
            } else {
                None
            }
        })
        .collect()
}

fn centre(m: &Menu, action: &Action) -> [f32; 2] {
    let w = m.widgets.iter().find(|w| &w.action == action).unwrap();
    [w.rect[0] + w.rect[2] / 2.0, w.rect[1] + w.rect[3] / 2.0]
}

#[test]
fn main_menu_and_sub_screens() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    let measure = |t: &str| t.len() as f32 * 6.0;

    // Main menu: the designer's panel sprite, the title, the Settings /
    // Groups icon buttons, and no "Settings • Groups" hint line.
    let main = m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure);
    assert!(
        main.iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == PANEL_MAIN.0))
    );
    assert!(texts(&main).iter().any(|x| x == "Voice Chat"));
    assert!(
        m.widgets
            .iter()
            .any(|w| w.action == Action::Open(MenuScreen::Settings))
    );
    assert!(
        m.widgets
            .iter()
            .any(|w| w.action == Action::Open(MenuScreen::Groups))
    );
    assert!(
        m.widgets
            .iter()
            .any(|w| w.action == Action::Open(MenuScreen::Volumes))
    );
    assert!(
        !texts(&main).iter().any(|x| x.contains('\u{2022}')),
        "hint line must be gone: {:?}",
        texts(&main)
    );

    // Settings screen: the sub panel, the device sections, the VU strip
    // and the hotkeys. The strip reports the pointer's handle position.
    m.act(Action::Open(MenuScreen::Settings));
    let sd = m.draw(&view(), [480.0, 320.0], [0.0, 0.0], &measure);
    assert!(
        sd.iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == PANEL_SUB.0))
    );
    let s = texts(&sd);
    for want in [
        "Devices",
        "Levels",
        "Microphone",
        "Speakers",
        "Default",
        "Hotkeys",
        "Push to talk",
        "Caps Lock",
        "not bound",
    ] {
        assert!(s.iter().any(|x| x == want), "{want} missing from {s:?}");
    }
    assert!(
        m.widgets
            .iter()
            .any(|w| w.action == Action::OpenCombo(ComboKind::InputDevice))
    );
    let track = m.hit_rect(&Action::ThresholdAt(0.0)).unwrap();
    assert_eq!(
        m.hit([track[0], track[1] + 5.0]),
        Some(Action::ThresholdAt(0.0))
    );
    assert_eq!(
        m.hit([track[0] + track[2] / 2.0, track[1] + 5.0]),
        Some(Action::ThresholdAt(0.5))
    );
    assert_eq!(
        m.hit([track[0] + track[2] - 1.0, track[1] + 5.0]),
        Some(Action::ThresholdAt(1.0))
    );

    // Groups screen: the groups, their members, and a Join hit area.
    m.act(Action::Open(MenuScreen::Groups));
    let g = texts(&m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure));
    for want in ["Builders", "Alex", "Secret"] {
        assert!(g.iter().any(|x| x == want), "{want} missing from {g:?}");
    }
    let join = centre(&m, &Action::Join(1));
    assert_eq!(m.hit(join), Some(Action::Join(1)));

    m.act(Action::Open(MenuScreen::Volumes));
    let volume_draws = m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure);
    assert!(
        volume_draws
            .iter()
            .any(|d| matches!(d, Draw::PlayerFace { uuid: 10, .. }))
    );
    let volumes = texts(&volume_draws);
    for want in [
        "Player volumes",
        "Alex",
        "100%",
        "Audio player · 000000ff",
        "70%",
    ] {
        assert!(
            volumes.iter().any(|x| x == want),
            "{want} missing from {volumes:?}"
        );
    }
    let slider = m.hit_rect(&Action::PlayerVolume(10, 100)).unwrap();
    assert_eq!(
        m.hit([slider[0], slider[1] + 7.0]),
        Some(Action::PlayerVolume(10, 0))
    );
    assert_eq!(
        m.hit([slider[0] + slider[2] / 2.0, slider[1] + 7.0]),
        Some(Action::PlayerVolume(10, 100))
    );
    assert_eq!(
        m.hit([slider[0] + slider[2] - 1.0, slider[1] + 7.0]),
        Some(Action::PlayerVolume(10, 200))
    );
    assert_eq!(
        m.act(Action::PlayerVolume(10, 100)),
        Some(Action::PlayerVolume(10, 100))
    );
    assert_eq!(
        m.drag([slider[0] + 4.0 + (slider[2] - 8.0) * 0.75, slider[1] + 7.0]),
        Some(Action::PlayerVolume(10, 150))
    );
    assert!(m.end_drag());
    let mut many = view();
    for i in 2..14 {
        many.volume_sources.push(VolumeRow {
            uuid: i,
            category: None,
            name: format!("Source {i}"),
            description: None,
            icon: None,
            head: false,
            indented: false,
            volume: 100,
            speaking: false,
            activity: 0,
            distance: None,
        });
    }
    m.scroll_by(-20);
    let end = texts(&m.draw(&many, [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(
        end.iter().any(|t| t == "Source 13"),
        "volume list did not reach its end: {end:?}"
    );

    // Escape steps back to the main menu, then closes.
    assert_eq!(m.key("key.keyboard.escape", false), None);
    assert_eq!(m.screen, MenuScreen::Main);
    assert_eq!(m.key("key.keyboard.escape", false), Some(Action::Close));
}

#[test]
fn volume_search_filters_immediately() {
    crate::i18n::set_language("en_us");
    let measure = |t: &str| t.len() as f32 * 6.0;
    let mut m = Menu::default();
    m.open(Some('v'));
    m.act(Action::Open(MenuScreen::Volumes));
    let initial = texts(&m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(
        initial
            .iter()
            .any(|t| t == "Search players or audio sources")
    );

    m.act(Action::Focus(Field::Search));
    for c in "ALEX".chars() {
        m.char_typed(c);
    }
    let filtered = texts(&m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(filtered.iter().any(|t| t == "ALEX_"));
    assert!(filtered.iter().any(|t| t == "Alex"));
    assert!(!filtered.iter().any(|t| t == "Audio player · 000000ff"));
    assert_eq!(m.key("key.keyboard.enter", false), None);

    m.volume_search = "nobody".into();
    let empty = texts(&m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(
        empty
            .iter()
            .any(|t| t == "No matching players or audio sources")
    );
    assert!(!empty.iter().any(|t| t == "Alex"));
}

#[test]
fn settings_cards_fit_regular_and_compact_screens() {
    crate::i18n::set_language("en_us");
    let measure = |t: &str| t.len() as f32 * 6.0;
    for (screen_h, panel_h, gap) in [(320.0, 314.0, 4.0), (240.0, 240.0, 2.0)] {
        let mut m = Menu::default();
        m.open(Some('v'));
        m.screen = MenuScreen::Settings;
        let draws = m.draw(&view(), [480.0, screen_h], [0.0, 0.0], &measure);
        let mut cards: Vec<[f32; 4]> = draws
            .iter()
            .filter_map(|d| match d {
                Draw::Fill(rect, colour) if *colour == CARD_OUT && rect[3] > 40.0 => Some(*rect),
                _ => None,
            })
            .collect();
        cards.sort_by(|a, b| a[1].total_cmp(&b[1]));
        assert_eq!(cards.len(), 3);
        let panel_top = (screen_h - panel_h) / 2.0;
        let panel_bottom = panel_top + panel_h;
        assert!(cards[0][1] >= panel_top + 22.0);
        assert!(cards[2][1] + cards[2][3] <= panel_bottom - SUB_BORDER);
        for pair in cards.windows(2) {
            assert_eq!(pair[1][1] - pair[0][1] - pair[0][3], gap);
        }
        for widget in &m.widgets {
            assert!(
                widget.rect[1] >= panel_top
                    && widget.rect[1] + widget.rect[3] <= panel_bottom - SUB_BORDER
            );
        }
        let noise = m.hit_rect(&Action::ToggleNoise).unwrap();
        let method = m
            .hit_rect(&Action::OpenCombo(ComboKind::Activation))
            .unwrap();
        let track = m.hit_rect(&Action::ThresholdAt(0.0)).unwrap();
        assert!(
            noise[1] + noise[3] < method[1],
            "toggle row touches the method row"
        );
        assert!(
            method[1] + method[3] < track[1],
            "method row touches the meter"
        );
        assert!(
            method[2] <= 112.0,
            "method combobox is too wide: {}",
            method[2]
        );
    }
}

#[test]
fn group_list_and_create_form_fit_and_navigate() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.screen = MenuScreen::Groups;
    let measure = |t: &str| t.len() as f32 * 6.0;
    let mut listed = view();
    listed.groups.push(GroupRow {
        id: 100,
        name: "Alpha".into(),
        has_password: false,
        members: vec!["Me".into()],
        ours: true,
    });
    let list = m.draw(&listed, [480.0, 270.0], [0.0, 0.0], &measure);
    assert!(m.widgets.iter().any(|w| w.action == Action::ShowCreate));
    assert!(texts(&list).iter().any(|t| t == "Available groups"));
    assert!(
        list.iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == IC_JOIN))
    );
    assert!(
        list.iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == IC_LEAVE))
    );
    assert!(!texts(&list).iter().any(|t| t == "Join" || t == "Leave"));
    for widget in &m.widgets {
        assert!(widget.rect[1] >= 15.0 && widget.rect[1] + widget.rect[3] <= 255.0);
    }

    let mut many = listed;
    for i in 3..12 {
        many.groups.push(GroupRow {
            id: i,
            name: format!("Group {i}"),
            has_password: false,
            members: Vec::new(),
            ours: false,
        });
    }
    m.scroll_by(-20);
    let end = texts(&m.draw(&many, [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(
        end.iter().any(|t| t == "Group 11"),
        "continuous scroll did not reach the end: {end:?}"
    );
    assert!(!end.iter().any(|t| t.contains(" of ")));

    m.act(Action::ShowCreate);
    assert!(m.creating && m.focus == Some(Field::Name));
    let form = m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure);
    let form_text = texts(&form);
    for want in [
        "New group",
        "Group type",
        "name",
        "password (optional)",
        "No password",
        "Hear nearby players; they can't hear the group.",
    ] {
        assert!(
            form_text.iter().any(|t| t == want),
            "{want} missing from {form_text:?}"
        );
    }
    assert!(m.widgets.iter().any(|w| w.action == Action::Create));
    m.act(Action::OpenCombo(ComboKind::GroupKind));
    assert_eq!(m.act(Action::PickGroupKind(1)), None);
    let open = texts(&m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(
        open.iter()
            .any(|t| t == "Nearby players and the group hear each other.")
    );
    m.act(Action::OpenCombo(ComboKind::GroupKind));
    assert_eq!(m.act(Action::PickGroupKind(2)), None);
    let isolated = texts(&m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(
        isolated
            .iter()
            .any(|t| t == "Only group members hear each other.")
    );
    m.act(Action::Back);
    assert!(!m.creating && m.screen == MenuScreen::Groups);
    m.act(Action::ShowCreate);
    m.act(Action::CancelCreate);
    assert!(!m.creating && m.focus.is_none());
}

#[test]
fn vu_meter_layers_full_track_veil_and_vanilla_handle() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.screen = MenuScreen::Settings;
    let measure = |t: &str| t.len() as f32 * 6.0;
    let draws = m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure);
    let (track_index, src, dst) = draws
        .iter()
        .enumerate()
        .find_map(|(i, d)| match d {
            Draw::Sprite { name, src, dst } if *name == TRACK => Some((i, *src, *dst)),
            _ => None,
        })
        .unwrap();
    assert_eq!(src, [0.0, 0.0, 226.0, 18.0]);
    let (veil_index, veil) = draws
        .iter()
        .enumerate()
        .find_map(|(i, d)| match d {
            Draw::Fill(rect, colour) if *colour == 0x8010_1014 => Some((i, *rect)),
            _ => None,
        })
        .unwrap();
    assert!(track_index < veil_index);
    assert!(veil[0] > dst[0] + dst[2] / 2.0 && veil[2] < dst[2]);
    assert!(
        draws.iter().enumerate().any(|(i, d)| i > veil_index
            && matches!(d, Draw::Sprite { name, .. } if *name == SLIDER_HANDLE))
    );

    let track = m.hit_rect(&Action::ThresholdAt(0.0)).unwrap();
    let hover = [track[0] + track[2] / 2.0, track[1] + 4.0];
    let hovered = m.draw(&view(), [480.0, 270.0], hover, &measure);
    assert!(
        hovered
            .iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == SLIDER_HANDLE_HOVER))
    );

    let mut idle_view = view();
    idle_view.level_db = crate::net::IDLE_LEVEL_DB;
    let idle = m.draw(&idle_view, [480.0, 270.0], [0.0, 0.0], &measure);
    let track = idle
        .iter()
        .find_map(|d| match d {
            Draw::Sprite { name, dst, .. } if *name == TRACK => Some(*dst),
            _ => None,
        })
        .unwrap();
    let veil = idle
        .iter()
        .find_map(|d| match d {
            Draw::Fill(rect, colour) if *colour == 0x8010_1014 => Some(*rect),
            _ => None,
        })
        .unwrap();
    assert_eq!(veil, track);
}

#[test]
fn speech_mode_shows_probability_without_a_draggable_threshold() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.screen = MenuScreen::Settings;
    let measure = |t: &str| t.len() as f32 * 6.0;
    let mut speech = view();
    speech.settings.activation = crate::Activation::Speech;
    speech.settings.auto_gain = true;
    speech.speech = 0.75;
    speech.mic_test = true;
    speech.speaker_test = true;

    let draws = m.draw(&speech, [480.0, 320.0], [0.0, 0.0], &measure);
    let labels = texts(&draws);
    assert!(labels.iter().any(|text| text == "Speech probability"));
    assert!(labels.iter().any(|text| text == "75%"));
    assert!(labels.iter().any(|text| text == "Automatic"));
    assert_eq!(labels.iter().filter(|text| *text == "Stop").count(), 2);
    assert!(m.hit_rect(&Action::ThresholdAt(0.0)).is_none());
    assert!(
        draws
            .iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == SLIDER_HANDLE))
    );
}

#[test]
fn advanced_audio_settings_explain_latency_and_expose_all_controls() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.act(Action::Open(MenuScreen::Advanced));
    let measure = |t: &str| t.len() as f32 * 6.0;
    let draws = m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure);
    let labels = texts(&draws);
    for expected in [
        "Advanced",
        "Output buffer",
        "60 ms",
        "More buffering adds latency but smooths jitter.",
        "Reorder packets",
        "Spatial audio",
    ] {
        assert!(
            labels.iter().any(|text| text == expected),
            "{expected}: {labels:?}"
        );
    }
    assert!(m.hit_rect(&Action::OutputBuffer(1)).is_some());
    assert!(m.hit_rect(&Action::TogglePacketBuffering).is_some());
    assert!(m.hit_rect(&Action::OpenCombo(ComboKind::Spatial)).is_some());
}

#[test]
fn recording_control_is_permission_gated_and_shows_duration() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    let measure = |t: &str| t.len() as f32 * 6.0;
    let mut recording = view();
    m.draw(&recording, [480.0, 270.0], [0.0, 0.0], &measure);
    assert!(m.hit_rect(&Action::ToggleRecording).is_none());

    recording.recording_allowed = true;
    recording.recording = Some(std::time::Duration::from_secs(61));
    m.draw(&recording, [480.0, 270.0], [0.0, 0.0], &measure);
    let button = m.hit_rect(&Action::ToggleRecording).unwrap();
    let draws = m.draw(
        &recording,
        [480.0, 270.0],
        [button[0] + 2.0, button[1] + 2.0],
        &measure,
    );
    assert!(texts(&draws).iter().any(|text| text == "Recording · 01:01"));
    assert!(
        draws
            .iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == IC_RECORD))
    );
}

#[test]
fn invite_list_uses_the_sunken_list_style() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.screen = MenuScreen::Invite;
    let measure = |t: &str| t.len() as f32 * 6.0;
    let mut invite = view();
    invite.invite_players = vec![
        InviteRow {
            uuid: 11,
            name: "Alex".into(),
        },
        InviteRow {
            uuid: 12,
            name: "Bob".into(),
        },
    ];
    let draws = m.draw(&invite, [480.0, 270.0], [-1.0, -1.0], &measure);
    let labels = texts(&draws);
    assert!(labels.iter().any(|t| t == "Alex"), "{labels:?}");
    assert!(labels.iter().any(|t| t == "Bob"), "{labels:?}");
    assert!(
        draws
            .iter()
            .any(|d| matches!(d, Draw::Fill(_, colour) if *colour == 0xF018_181C))
    );
    assert!(
        draws
            .iter()
            .any(|d| matches!(d, Draw::Sprite { name, .. } if *name == IC_PLAYER_VOLUME))
    );
    assert!(
        draws
            .iter()
            .any(|d| matches!(d, Draw::PlayerFace { uuid: 11, .. }))
    );
    assert!(m.hit_rect(&Action::Invite(11)).is_some());
    assert!(m.hit_rect(&Action::Invite(12)).is_some());

    invite.invite_players.clear();
    let empty = texts(&m.draw(&invite, [480.0, 270.0], [-1.0, -1.0], &measure));
    assert!(
        empty.iter().any(|t| t == "No players to invite"),
        "{empty:?}"
    );
}

#[test]
fn device_dropdown_lists_and_picks() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.screen = MenuScreen::Settings;
    let measure = |t: &str| t.len() as f32 * 6.0;
    let v = view();
    m.draw(&v, [480.0, 270.0], [-1.0, -1.0], &measure);
    // Opening the microphone picker shows the default and the devices.
    assert_eq!(m.act(Action::OpenCombo(ComboKind::InputDevice)), None);
    assert!(m.combo.is_some());
    let d = texts(&m.draw(&v, [480.0, 270.0], [-1.0, -1.0], &measure));
    assert!(d.iter().any(|x| x == "USB Mic"), "{d:?}");
    // Picking a device closes the list and hands the choice to the session.
    let pick = Action::PickDevice {
        input: true,
        name: Some("USB Mic".into()),
    };
    assert_eq!(m.hit(centre(&m, &pick)), Some(pick.clone()));
    assert_eq!(m.act(pick.clone()), Some(pick));
    assert!(m.combo.is_none());
    // Escape closes the list before it leaves the screen.
    m.act(Action::OpenCombo(ComboKind::InputDevice));
    assert_eq!(m.key("key.keyboard.escape", false), None);
    assert!(m.combo.is_none());
    assert_eq!(m.screen, MenuScreen::Settings);
}

#[test]
fn hovering_an_icon_shows_a_tooltip() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    let measure = |t: &str| t.len() as f32 * 6.0;
    // Draw once to lay out the widgets, find the mute button, hover it.
    m.draw(&view(), [480.0, 270.0], [-1.0, -1.0], &measure);
    let mute = centre(&m, &Action::Mute);
    let draws = m.draw(&view(), [480.0, 270.0], mute, &measure);
    assert!(
        texts(&draws).iter().any(|t| t.contains("Microphone")),
        "tooltip missing: {:?}",
        texts(&draws)
    );
}

#[test]
fn activation_method_opens_the_shared_combobox() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.act(Action::Open(MenuScreen::Settings));
    let measure = |t: &str| t.len() as f32 * 6.0;
    let face = m.act(Action::OpenCombo(ComboKind::Activation));
    assert_eq!(face, None);
    let draws = m.draw(&view(), [480.0, 320.0], [0.0, 0.0], &measure);
    assert!(
        m.widgets
            .iter()
            .any(|w| w.action == Action::OpenCombo(ComboKind::Activation))
    );
    let labels = texts(&draws);
    assert!(labels.iter().any(|t| t == "Threshold"), "{labels:?}");
    assert!(labels.iter().any(|t| t == "Speech"), "{labels:?}");
    assert!(
        m.hit_rect(&Action::PickActivation(crate::Activation::Speech))
            .is_some()
    );
    assert_eq!(
        m.act(Action::PickActivation(crate::Activation::Speech)),
        Some(Action::PickActivation(crate::Activation::Speech))
    );
    assert!(m.combo.is_none());
}

#[test]
fn back_returns_to_parent_screens() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.act(Action::Open(MenuScreen::Settings));
    m.act(Action::Open(MenuScreen::Advanced));
    m.act(Action::Back);
    assert_eq!(m.screen, MenuScreen::Settings);
    m.act(Action::Open(MenuScreen::Groups));
    m.act(Action::Open(MenuScreen::Invite));
    m.act(Action::Back);
    assert_eq!(m.screen, MenuScreen::Groups);
    m.act(Action::Back);
    assert_eq!(m.screen, MenuScreen::Main);
}

#[test]
fn all_hotkeys_are_shown_in_two_columns() {
    crate::i18n::set_language("en_us");
    let measure = |t: &str| t.len() as f32 * 6.0;
    let mut v = view();
    v.hotkeys = (0..9)
        .map(|i| (format!("Hotkey {i}"), format!("F{i}")))
        .collect();
    for screen_h in [320.0, 240.0] {
        let mut m = Menu::default();
        m.open(Some('v'));
        m.screen = MenuScreen::Settings;
        let draws = m.draw(&v, [480.0, screen_h], [0.0, 0.0], &measure);
        let labels = texts(&draws);
        for i in 0..9 {
            let what = format!("Hotkey {i}");
            assert!(
                labels.iter().any(|t| t == &what),
                "{what} missing: {labels:?}"
            );
        }
        assert!(
            draws
                .iter()
                .any(|d| matches!(d, Draw::Fill(rect, _) if rect[1] + rect[3] <= screen_h - 8.0))
        );
    }
}

#[test]
fn localises_the_menu() {
    crate::i18n::set_language("ru_ru");
    let mut m = Menu::default();
    m.open(Some('v'));
    let measure = |t: &str| t.len() as f32 * 6.0;
    let main = texts(&m.draw(&view(), [480.0, 270.0], [0.0, 0.0], &measure));
    assert!(main.iter().any(|x| x == "Голосовой чат"), "{main:?}");
    crate::i18n::set_language("en_us");
}

/// Writes each screen's draw list to JSON in the scratchpad for a visual
/// preview (`DUMP_MENU=<dir> cargo test dump_menu_json`). Off by default.
#[test]
fn dump_menu_json() {
    let Ok(dir) = std::env::var("DUMP_MENU") else {
        return;
    };
    crate::i18n::set_language(&std::env::var("DUMP_LANG").unwrap_or_else(|_| "en_us".into()));
    let measure = |t: &str| t.chars().count() as f32 * 6.0;
    let mut v = view();
    v.status = ("Connected (protocol 2.7)".into(), 0x55FF55);
    v.settings.mic_gain = 125;
    v.settings.input_device = Some("USB Microphone".into());
    v.settings.output_device = Some("Headphones".into());
    v.hotkeys[2].1 = "Left Alt".into();
    v.groups = vec![
        GroupRow {
            id: 3,
            name: "Expedition".into(),
            has_password: false,
            members: vec![
                "JKearnsl".into(),
                "Alice".into(),
                "Bob".into(),
                "Charlie".into(),
            ],
            ours: true,
        },
        GroupRow {
            id: 4,
            name: "Builders".into(),
            has_password: false,
            members: vec!["Alice".into(), "Bob".into()],
            ours: false,
        },
        GroupRow {
            id: 5,
            name: "Miners".into(),
            has_password: false,
            members: vec!["Charlie".into()],
            ours: false,
        },
        GroupRow {
            id: 6,
            name: "Redstone Lab".into(),
            has_password: true,
            members: vec![],
            ours: false,
        },
    ];
    v.volume_sources = vec![
        VolumeRow {
            uuid: 10,
            category: None,
            name: "Alice".into(),
            description: None,
            icon: None,
            head: false,
            indented: false,
            volume: 125,
            speaking: true,
            activity: 12,
            distance: Some(3.0),
        },
        VolumeRow {
            uuid: 11,
            category: None,
            name: "Bob".into(),
            description: None,
            icon: None,
            head: false,
            indented: false,
            volume: 80,
            speaking: false,
            activity: 8,
            distance: Some(5.0),
        },
        VolumeRow {
            uuid: 12,
            category: None,
            name: "JKearnsl".into(),
            description: None,
            icon: None,
            head: false,
            indented: false,
            volume: 100,
            speaking: false,
            activity: 6,
            distance: Some(0.0),
        },
        VolumeRow {
            uuid: 13,
            category: None,
            name: "Charlie".into(),
            description: None,
            icon: None,
            head: false,
            indented: false,
            volume: 60,
            speaking: false,
            activity: 3,
            distance: Some(8.0),
        },
        VolumeRow {
            uuid: 14,
            category: None,
            name: "Audio player · 000000ff".into(),
            description: None,
            icon: None,
            head: false,
            indented: false,
            volume: 70,
            speaking: false,
            activity: 1,
            distance: None,
        },
    ];
    let json = |d: &Draw| -> String {
        match d {
            Draw::Fill(r, a) => format!(
                "{{\"t\":\"fill\",\"r\":[{},{},{},{}],\"c\":{}}}",
                r[0], r[1], r[2], r[3], a
            ),
            Draw::Label(s, p, c, sh) => format!(
                "{{\"t\":\"text\",\"s\":{:?},\"p\":[{},{}],\"c\":{},\"sh\":{}}}",
                s, p[0], p[1], c, sh
            ),
            Draw::Sprite { name, src, dst } => format!(
                "{{\"t\":\"sprite\",\"n\":{:?},\"src\":[{},{},{},{}],\"dst\":[{},{},{},{}]}}",
                name, src[0], src[1], src[2], src[3], dst[0], dst[1], dst[2], dst[3]
            ),
            Draw::PlayerFace { uuid, dst } => format!(
                "{{\"t\":\"face\",\"u\":{},\"dst\":[{},{},{},{}]}}",
                uuid, dst[0], dst[1], dst[2], dst[3]
            ),
        }
    };
    for (file, screen, mouse, size) in [
        ("main", MenuScreen::Main, [-1.0, -1.0], [480.0, 270.0]),
        ("settings", MenuScreen::Settings, [0.0, 0.0], [480.0, 270.0]),
        (
            "settings_compact",
            MenuScreen::Settings,
            [0.0, 0.0],
            [480.0, 240.0],
        ),
        ("groups", MenuScreen::Groups, [0.0, 0.0], [480.0, 270.0]),
        (
            "groups_create",
            MenuScreen::Groups,
            [0.0, 0.0],
            [480.0, 270.0],
        ),
        ("volumes", MenuScreen::Volumes, [0.0, 0.0], [480.0, 270.0]),
    ] {
        let mut m = Menu::default();
        m.open(Some('v'));
        m.screen = screen;
        if file == "groups_create" {
            m.act(Action::ShowCreate);
            m.name = "North Expedition".into();
            m.password = "secret".into();
            m.kind = 1;
            m.focus = None;
        }
        let draws = m.draw(&v, size, mouse, &measure);
        let body: Vec<String> = draws.iter().map(json).collect();
        std::fs::write(
            format!("{dir}/menu_{file}.json"),
            format!("[{}]", body.join(",")),
        )
        .unwrap();
    }
}

#[test]
fn typing_a_new_group_and_creating_it() {
    crate::i18n::set_language("en_us");
    let mut m = Menu::default();
    m.open(Some('v'));
    m.char_typed('v');
    assert_eq!(m.act(Action::Focus(Field::Name)), None);
    for c in "Team A".chars() {
        m.char_typed(c);
    }
    m.key("key.keyboard.tab", false);
    for c in "p w".chars() {
        m.char_typed(c);
    }
    assert_eq!((m.name.as_str(), m.password.as_str()), ("Team A", "pw"));
    m.act(Action::PickGroupKind(1));
    assert_eq!(m.kind, 1);
    assert_eq!(m.key("key.keyboard.enter", false), Some(Action::Create));
    assert_eq!(m.key("key.keyboard.escape", false), None);
    assert_eq!(m.key("key.keyboard.escape", false), Some(Action::Close));
}
