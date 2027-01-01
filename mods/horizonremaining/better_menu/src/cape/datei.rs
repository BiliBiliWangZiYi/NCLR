//! Das gewöhnliche Fenster des Systems, um eine Datei auszusuchen.
use crate::cape::sprache::t as tr;
use std::path::PathBuf;

/// Fragt nach einem Bild und wartet, bis das Fenster zu ist; also nie im Zeichenfaden aufrufen.
#[cfg(windows)]
pub fn waehle_bild() -> Result<Option<PathBuf>, String> {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    type Griff = *mut c_void;
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> Griff;
        fn GetProcAddress(modul: Griff, name: *const u8) -> Griff;
    }
    /// `OPENFILENAMEW`
    #[repr(C)]
    struct Frage {
        groesse: u32,
        fenster: Griff,
        instanz: Griff,
        filter: *const u16,
        eigener: *mut u16,
        eigener_max: u32,
        filter_nr: u32,
        datei: *mut u16,
        datei_max: u32,
        titel: *mut u16,
        titel_max: u32,
        ordner: *const u16,
        ueberschrift: *const u16,
        schalter: u32,
        ab: u16,
        endung_ab: u16,
        endung: *const u16,
        daten: isize,
        haken: Griff,
        vorlage: *const u16,
        frei: Griff,
        frei2: u32,
        mehr: u32,
    }
    // Muss da sein, darf leer sein, und vor allem: den Arbeitsordner des Spiels nicht ändern.
    const SCHALTER: u32 = 0x0008_0000 | 0x1000 | 0x0800 | 0x0008 | 0x0004;
    let weit = |t: &str| -> Vec<u16> { t.encode_utf16().chain([0]).collect() };
    let filter = weit("Bilder (PNG, JPG, WebP, GIF)\0*.png;*.jpg;*.jpeg;*.webp;*.gif\0");
    let titel = weit(tr("Bild für den Umhang", "Picture for the cape"));
    let mut datei = vec![0u16; 4096];
    let (dialoge, nutzer) = (weit("comdlg32.dll"), weit("user32.dll"));
    // SAFETY: beide Bibliotheken gehören zu Windows und bleiben geladen; die Funktionen haben genau
    // diese Form, und alle Zeiger zeigen auf Puffer, die bis nach dem Aufruf leben.
    let gewaehlt = unsafe {
        let frag = GetProcAddress(LoadLibraryW(dialoge.as_ptr()), c"GetOpenFileNameW".as_ptr().cast());
        if frag.is_null() {
            return Err(tr("Windows bietet hier keine Dateiauswahl.", "Windows has no file dialog here.").into());
        }
        let frag: unsafe extern "system" fn(*mut Frage) -> i32 = std::mem::transmute(frag);
        // Über dem Spiel, nicht dahinter.
        let vorne = GetProcAddress(LoadLibraryW(nutzer.as_ptr()), c"GetForegroundWindow".as_ptr().cast());
        let fenster = if vorne.is_null() {
            std::ptr::null_mut()
        } else {
            let vorne: unsafe extern "system" fn() -> Griff = std::mem::transmute(vorne);
            vorne()
        };
        let mut f: Frage = std::mem::zeroed();
        f.groesse = std::mem::size_of::<Frage>() as u32;
        f.fenster = fenster;
        f.filter = filter.as_ptr();
        f.datei = datei.as_mut_ptr();
        f.datei_max = datei.len() as u32;
        f.ueberschrift = titel.as_ptr();
        f.schalter = SCHALTER;
        frag(&mut f) != 0
    };
    let ende = datei.iter().position(|c| *c == 0).unwrap_or(0);
    Ok((gewaehlt && ende > 0).then(|| PathBuf::from(OsString::from_wide(&datei[..ende]))))
}

#[cfg(not(windows))]
pub fn waehle_bild() -> Result<Option<PathBuf>, String> {
    let (programm, argumente): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("osascript", &["-e", "POSIX path of (choose file of type {\"public.png\", \"public.jpeg\", \"com.compuserve.gif\"})"])
    } else {
        ("zenity", &["--file-selection", "--title=Bild aussuchen", "--file-filter=Bilder | *.png *.jpg *.jpeg *.webp *.gif"])
    };
    let aus = std::process::Command::new(programm).args(argumente).output().map_err(|_| tr("Zieh die Datei bitte ins Fenster.", "Please drop the file onto the window.").to_owned())?;
    let pfad = String::from_utf8_lossy(&aus.stdout).trim().to_owned();
    Ok((!pfad.is_empty()).then(|| pfad.into()))
}
