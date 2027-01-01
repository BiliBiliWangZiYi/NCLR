// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
use super::*;

fn file(n: usize, account: bool) -> Choice {
    Choice { kind: Kind::File, value: format!("{n:040x}"), label: n.to_string(), account, ..Choice::default() }
}

fn picture(alpha: u8) -> Picture {
    (64, 64, [10, 20, 30, alpha].repeat(64 * 64))
}

#[test]
fn history_keeps_copies_of_the_accounts_skin_longest() {
    let mut history = add_to_history(&[], file(100, true));
    for n in 0..20 {
        history = add_to_history(&history, file(n, false));
    }
    assert_eq!((history.len(), history[0].label.as_str()), (HISTORY_SIZE, "19"));
    assert!(history.iter().any(|c| c.account));
    let again = remember(&history, &Choice { slim: true, ..file(100, false) });
    assert!(again[0].account && again[0].slim && again.len() == HISTORY_SIZE);
}

#[test]
fn players_are_the_same_whatever_the_case_of_their_names() {
    let named = |name: &str| Choice { kind: Kind::Player, value: name.into(), ..Choice::default() };
    assert!(named("Notch").is_same(&named("notch")) && !named("Notch").is_same(&named("jeb_")));
    assert_eq!(add_to_history(&[named("Notch")], named("notch")).len(), 1);
}

#[test]
fn what_was_written_is_read_back() {
    let player = Choice {
        kind: Kind::Player,
        value: "jeb_".into(),
        label: "a \"b\", {c}".into(),
        slim: true,
        url: "http://textures.minecraft.net/texture/ab12".into(),
        cape: Some("http://textures.minecraft.net/texture/cd34".into()),
        when: 1_700_000_000_000,
        account: false,
    };
    let history = vec![player.clone(), file(7, true)];
    assert_eq!(parse(&write(&player, &history)), Some((player, history)));
    assert_eq!(parse(&write(&Choice::default(), &[])), Some((Choice::default(), vec![])));
    assert_eq!(parse("{\"current\": "), None);
}

#[test]
fn a_saved_name_never_leads_out_of_the_folder() {
    let evil = "{\"current\": {\"kind\": \"FILE\", \"value\": \"../../options\"}, \"history\": [{\"kind\": \"FILE\", \"value\": \"..\"}]}";
    assert_eq!(parse(evil), Some((Choice::default(), vec![])));
}

#[test]
fn only_mojangs_textures_are_got() {
    assert_eq!(texture_id("http://textures.minecraft.net/texture/ab12"), Some("ab12"));
    for url in ["http://textures.minecraft.net/texture/", "http://textures.minecraft.net/texture/../a", "https://example.com/texture/ab", "file:///ab"] {
        assert_eq!(texture_id(url), None, "{url}");
    }
}

#[test]
fn names_are_checked_before_they_are_looked_up() {
    assert!(is_name("jeb_") && is_name("A23456789012345") && !is_name(""));
    assert!(!is_name("a/b") && !is_name("a?b") && !is_name("abcdefghijklmnopq") && !is_name("имя"));
}

#[test]
fn slim_arms_are_told_by_the_pixels_they_leave_out() {
    let wide = picture(255);
    assert!(!is_slim(&wide));
    let mut slim = wide.clone();
    for (x, y) in (20..32).flat_map(|y| [(54, y), (55, y)]) {
        slim.2[(y * 64 + x) * 4 + 3] = 0;
    }
    assert!(is_slim(&slim));
    assert!(!is_slim(&(64, 32, vec![0; 64 * 32 * 4])));
}

#[test]
fn chosen_arms_win_except_on_the_games_own_skins() {
    assert!(arms_of("slim", false, false) && !arms_of("wide", true, false) && arms_of("auto", true, false));
    assert!(arms_of("wide", true, true) && !arms_of("slim", false, true));
}

#[test]
fn a_face_has_its_hat_over_it() {
    let mut skin = picture(255).2;
    for i in 0..64 {
        skin[((8 + i / 8) * 64 + 40 + i % 8) * 4 + 3] = 0;
    }
    assert_eq!(face(&skin).unwrap()[0], 0xFF0A_141E);
    let hat = (8 * 64 + 40) * 4;
    skin[hat..hat + 4].copy_from_slice(&[255, 0, 0, 255]);
    assert_eq!(face(&skin).unwrap()[..2], [0xFFFF_0000, 0xFF0A_141E]);
    assert_eq!(face(&[]), None);
}

#[test]
fn sizes_are_read_from_a_pngs_head() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([0, 0, 0, 64, 0, 0, 0, 32]);
    assert_eq!(png_size(&png), Some([64, 32]));
    assert_eq!((png_size(&png[..20]), png_size(b"GIF89a")), (None, None));
}

/// Held by a test that changes the store's folder.
static FOLDER: Mutex<()> = Mutex::new(());
static UPLOADS: Mutex<Vec<bool>> = Mutex::new(Vec::new());

/// A PNG's head is all that these look at.
fn png() -> Vec<u8> {
    [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &[0, 0, 0, 64, 0, 0, 0, 64]].concat()
}

fn net() -> Net {
    Net {
        decode: |_| Some(picture(255)),
        lay_out: |p| Some(p.2.clone()),
        lay_out_cape: |_| None,
        name: |_| "ab".repeat(20),
        today: || "2026-01-02".into(),
        online: || true,
        find: |_| Err(Lost::NoAnswer),
        get: |_| Some(png()),
        own: || Ok(Some(("http://textures.minecraft.net/texture/ab12".into(), true))),
        upload: |_, slim| {
            UPLOADS.lock().unwrap().push(slim);
            Some(200)
        },
    }
}

#[test]
fn an_account_gets_a_skin_only_once_its_own_is_kept() {
    let _alone = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let folder = std::env::temp_dir().join(format!("dreamsmenu-skins-{}", std::process::id()));
    store().folder = Some(folder.clone());
    let choice = Choice { kind: Kind::Player, value: "jeb_".into(), url: "http://textures.minecraft.net/texture/cd34".into(), slim: true, ..Choice::default() };

    for broken in [Net { own: || Err(()), ..net() }, Net { get: |_| None, ..net() }, Net { get: |_| Some(vec![0]), ..net() }] {
        assert!(send(&broken, &choice).is_err());
    }
    assert!(UPLOADS.lock().unwrap().is_empty() && history().is_empty());

    drop(std::fs::remove_dir_all(&folder));
    assert_eq!(send(&net(), &choice), Ok(()));
    assert_eq!(*UPLOADS.lock().unwrap(), [true]);
    let kept = history();
    assert!(kept.len() == 1 && kept[0].account && kept[0].slim && kept[0].label == "2026-01-02");
    assert!(folder.join("skins").join(format!("{}.png", "ab".repeat(20))).exists());
    let written = std::fs::read_to_string(folder.join("skins.json")).unwrap();
    assert_eq!(parse(&written).unwrap().1, kept);

    assert!(send(&Net { upload: |_, _| Some(401), ..net() }, &choice).is_err());
    assert!(send(&Net { own: || Ok(None), ..net() }, &choice).is_ok());
    drop(std::fs::remove_dir_all(&folder));
}

#[test]
fn a_file_is_checked_and_a_copy_of_it_kept() {
    let _alone = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let folder = std::env::temp_dir().join(format!("dreamsmenu-pick-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    store().folder = Some(folder.clone());
    let write = |name: &str, bytes: &[u8]| {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let (choice, _) = pick(&net(), &write("My skin.png", &png())).unwrap();
    assert_eq!((choice.kind, choice.label.as_str(), choice.slim), (Kind::File, "My skin", false));
    assert!(store().png(&choice.value).unwrap().exists());
    assert!(pick(&net(), &write("words.png", b"words")).unwrap_err().contains("not_png"));
    assert!(pick(&net(), &write("big.png", &vec![0; 2 << 20])).unwrap_err().contains("too_big"));
    assert!(pick(&net(), &folder.join("none.png")).unwrap_err().contains("read"));
    drop(std::fs::remove_dir_all(&folder));
}
