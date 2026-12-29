use crate::{Layout, Screen, safe, studio};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MIB: u64 = 1024 * 1024;
const LIMIT: u64 = 192 * MIB;
fn limit(path: &str) -> u64 {
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "mov" | "mp4" | "m4v" => 96 * MIB,
        "wav" | "ogg" | "m4a" | "mp3" => 32 * MIB,
        _ => 16 * MIB,
    }
}
const BAD: &str = "菜单文件损坏、路径不安全或超出大小限制。";
const EMPTY: &str = "没有找到支持的 FancyMenu 主界面或暂停界面。";
fn check(ok: bool) -> Result<()> {
    if !ok { Err(BAD.into()) } else { Ok(()) }
}
fn regular_dir(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_dir())
}
fn read(root: &Path, name: &str, limit: u64) -> Result<Vec<u8>> {
    check(safe(name) && regular_dir(root))?;
    let mut p = root.to_owned();
    for part in name.split('/') {
        p.push(part);
        check(!p.symlink_metadata()?.is_symlink())?;
    }
    let meta = p.metadata()?;
    check(meta.is_file() && meta.len() <= limit)?;
    let mut data = Vec::new();
    File::open(p)?.take(limit + 1).read_to_end(&mut data)?;
    check(data.len() as u64 <= limit)?;
    Ok(data)
}
fn json_file(root: &Path, name: &str) -> Result<Value> {
    if root.join(name).try_exists()? {
        Ok(serde_json::from_slice(&read(root, name, 128 * 1024)?)?)
    } else {
        Ok(json!({}))
    }
}
fn nested(
    root: &Path,
    relative: &str,
    depth: u8,
    paths: &mut Vec<String>,
    count: &mut usize,
) -> Result<()> {
    let dir = root.join(relative);
    check(depth < 10 && regular_dir(&dir))?;
    for item in fs::read_dir(dir)? {
        let entry = item?;
        *count += 1;
        check(*count <= 2048)?;
        let name = entry.file_name().into_string().map_err(|_| BAD)?;
        if name.starts_with('.') || name == "__MACOSX" {
            continue;
        }
        let path = format!("{relative}/{name}");
        check(safe(&path))?;
        let ty = entry.file_type()?;
        if ty.is_dir() {
            nested(root, &path, depth + 1, paths, count)?
        } else if ty.is_file() && path.ends_with(".txt") {
            paths.push(path);
            check(paths.len() <= 128)?
        } else {
            check(ty.is_file())?
        }
    }
    Ok(())
}
pub struct Bundle {
    pub root: PathBuf,
    pub layout: Layout,
    pub document: Value,
    pub fabric_document: Value,
    pub enabled: bool,
    pub(crate) fabric: bool,
    pub(crate) scenes: std::collections::HashSet<crate::Scene>,
    pub player: String,
    pub version: String,
    files: BTreeSet<String>,
    name: String,
    author: String,
    source_version: String,
    from_fancymenu: bool,
}
impl Bundle {
    pub fn open(root: &Path) -> Result<Self> {
        check(regular_dir(root))?;
        let state = json_file(root, "menu.json")?;
        if root.join("menu.json").exists() {
            check(state["format"] == 1 && state["enabled"].is_boolean())?
        }
        let profile = json_file(root, "profile.json").unwrap_or(Value::Null);
        let mut paths = vec![];
        nested(root, "customization", 0, &mut paths, &mut 0)?;
        let mut inputs = vec![];
        let mut remaining = 4 * MIB;
        for name in paths {
            let data = read(root, &name, remaining.min(MIB))?;
            remaining -= data.len() as u64;
            if let Ok(text) = String::from_utf8(data) {
                inputs.push((name, text))
            }
        }
        let (mut layout, document) = if root.join(studio::FILE).try_exists()? {
            let doc = serde_json::from_slice(&read(root, studio::FILE, studio::MAX_BYTES)?)?;
            let assets = studio::validate(&doc).ok_or(BAD)?;
            // An unedited FMP export also carries its original layout files.
            // Only keep these when they actually produced the Native document.
            let mut layout = (state["source"] == "fancymenu")
                .then(|| Layout::parse(inputs.into_iter()))
                .flatten()
                .filter(|raw| studio::document(raw) == doc)
                .unwrap_or_default();
            layout.live = true;
            layout.assets.extend(assets);
            layout.files.push(studio::FILE.into());
            (layout, doc)
        } else {
            let layout = Layout::parse(inputs.into_iter()).ok_or(EMPTY)?;
            let doc = studio::document(&layout);
            studio::validate(&doc).ok_or(BAD)?;
            (layout, doc)
        };
        // The original studio.json remains a standalone Native document, so
        // older readers can still open a dual-layout archive. Never infer the
        // active loader from a version string shared by Native and Fabric.
        let fabric_document = if root.join(studio::FABRIC_FILE).try_exists()? {
            let doc = serde_json::from_slice(&read(root, studio::FABRIC_FILE, studio::MAX_BYTES)?)?;
            let assets = studio::validate(&doc).ok_or(BAD)?;
            layout.assets.extend(assets);
            check(layout.assets.len() <= 256)?;
            layout.files.push(studio::FABRIC_FILE.into());
            layout.live = true;
            doc
        } else {
            studio::multiplayer(&document)
        };
        let from_fancymenu =
            !layout.files.iter().any(|p| p == studio::FILE) || state["source"] == "fancymenu";
        let mut files: BTreeSet<_> = layout.files.iter().cloned().collect();
        for key in ["menu.json", "profile.json"] {
            if root.join(key).is_file() && read(root, key, 128 * 1024).is_ok() {
                files.insert(key.into());
            }
        }
        let mut total = 0;
        let mut pixels = 0u64;
        for name in &layout.assets {
            let Ok(data) = read(root, name, limit(name)) else {
                layout.partial = true;
                continue;
            };
            total += data.len() as u64;
            check(total <= LIMIT - 6 * MIB)?;
            if !name.to_ascii_lowercase().ends_with(".png") {
                if data.is_empty() {
                    layout.partial = true;
                    continue;
                }
                files.insert(name.clone());
                continue;
            }
            let mut png = png::Decoder::new(std::io::Cursor::new(&data));
            let Ok(info) = png.read_header_info() else {
                layout.partial = true;
                continue;
            };
            let (w, h) = (info.width, info.height);
            pixels += u64::from(w) * u64::from(h);
            check(w <= 4096 && h <= 4096 && u64::from(w) * u64::from(h) <= 12 * 1024 * 1024)?;
            if pixels > 8 * 1024 * 1024 || info.animation_control.is_some() {
                layout.live = true;
            }
            files.insert(name.clone());
        }
        let name = state["name"]
            .as_str()
            .or_else(|| profile["title"].as_str())
            .or_else(|| Path::new(&layout.files[0]).file_stem()?.to_str())
            .unwrap_or("FancyMenu")
            .chars()
            .take(96)
            .collect();
        let author = profile["authors"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .take(5)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let source_version = profile["fancymenu_version"]
            .as_str()
            .unwrap_or("")
            .to_string();
        Ok(Self {
            layout,
            document,
            fabric_document,
            from_fancymenu,
            fabric: false,
            scenes: HashSet::new(),
            enabled: state["enabled"] != false,
            files,
            root: root.into(),
            name,
            author,
            source_version,
            player: String::new(),
            version: String::new(),
        })
    }
    pub fn images(&self) -> impl Iterator<Item = (&str, Vec<u8>)> {
        self.layout
            .assets
            .iter()
            .filter(|k| self.files.contains(*k) && k.to_ascii_lowercase().ends_with(".png"))
            .filter_map(|k| Some((k.as_str(), read(&self.root, k, 16 * MIB).ok()?)))
    }

    pub fn background_bytes(&self, name: &str) -> Option<Vec<u8>> {
        if crate::resource(name) != Some(name) || !self.files.contains(name) {
            return None;
        }
        read(&self.root, name, 16 * MIB).ok()
    }
    pub fn text(&self, raw: &str) -> String {
        raw.replace(r#"{"placeholder":"playername"}"#, &self.player)
            .replace("%playername%", &self.player)
            .replace("%username%", &self.player)
            .replace(r#"{"placeholder":"mcversion"}"#, &self.version)
            .replace("%mcversion%", &self.version)
    }
    fn state(&self) -> Value {
        let present = |id: &str| {
            [&self.document, &self.fabric_document].iter().any(|doc| {
                doc["pages"]
                    .as_array()
                    .is_some_and(|ps| ps.iter().any(|p| p["id"] == id))
            })
        };
        let source = if self.from_fancymenu {
            "fancymenu"
        } else {
            "studio"
        };
        json!({"format":1,"name":self.name,"enabled":self.enabled,"source":source,
        "sourceVersion":self.source_version,"screens":{"title":present("title"),"pause":present("pause")}})
    }
    pub fn info(&self) -> Value {
        let preview = |s: &Screen| {
            s.layers.iter().filter(|e| self.files.contains(&e.style.normal)).take(12)
            .map(|e|json!({"image":e.style.normal,"rect":e.bounds(640.,360.,[0.,0.,64.,64.]),"alpha":e.style.tint[3]})).collect::<Vec<_>>()
        };
        let bytes: u64 = self
            .files
            .iter()
            .filter_map(|p| self.root.join(p).metadata().ok())
            .map(|m| m.len())
            .sum();
        json!({"state":self.state(),"author":self.author,"bytes":bytes,"partial":self.layout.partial,
        "live":self.layout.live,"document":self.document,"fabricDocument":self.fabric_document,
        "files":self.files,"title":preview(&self.layout.title),"pause":preview(&self.layout.pause)})
    }
    fn stage(&self, dst: &Path) -> Result<()> {
        fs::create_dir(dst)?;
        for name in &self.files {
            if name == "menu.json" {
                continue;
            }
            let path = dst.join(name);
            fs::create_dir_all(path.parent().ok_or(BAD)?)?;
            File::create_new(path)?.write_all(&read(&self.root, name, limit(name))?)?;
        }
        fs::write(dst.join("menu.json"), self.state().to_string())?;
        Ok(())
    }
    fn export(&self, dst: &Path) -> Result<()> {
        let mut zip = ZipWriter::new(File::create_new(dst)?);
        for name in &self.files {
            if name == "menu.json" {
                continue;
            }
            zip.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
            )?;
            zip.write_all(&read(&self.root, name, limit(name))?)?;
        }
        // Export both layouts, including legacy menus that were never opened
        // in the editor. Assets are shared by path and only written once.
        for (name, doc) in [
            (studio::FILE, &self.document),
            (studio::FABRIC_FILE, &self.fabric_document),
        ] {
            if !self.files.contains(name) {
                let bytes = serde_json::to_vec(doc)?;
                check(bytes.len() as u64 <= studio::MAX_BYTES)?;
                zip.start_file(name, SimpleFileOptions::default())?;
                zip.write_all(&bytes)?;
            }
        }
        zip.start_file("menu.json", SimpleFileOptions::default())?;
        zip.write_all(self.state().to_string().as_bytes())?;
        zip.finish()?.sync_all()?;
        Ok(())
    }
}
fn locate(path: &Path) -> Result<PathBuf> {
    for rel in [
        "",
        "nclr-menu",
        "fancymenu",
        "config/nclr-menu",
        "config/fancymenu",
        "overrides/config/fancymenu",
        "client-overrides/config/fancymenu",
    ] {
        let mut p = path.to_path_buf();
        if !regular_dir(path)
            || !rel.split('/').all(|part| {
                p.push(part);
                regular_dir(&p)
            })
        {
            continue;
        }
        if regular_dir(&p.join("customization")) {
            return Ok(p);
        }
    }
    Err(EMPTY.into())
}
// Only extract menu inputs to an empty scratch directory. Never let a ZIP
// destination control which instance or which configuration is replaced.
fn unpack(source: &Path, tmp: &Path) -> Result<PathBuf> {
    check(source.symlink_metadata()?.is_file() && source.metadata()?.len() <= LIMIT)?;
    let mut zip = ZipArchive::new(File::open(source)?)?;
    check(zip.len() <= 4096)?;
    fs::create_dir(tmp)?;
    let mut names = HashSet::new();
    let mut roots = BTreeSet::new();
    let mut total = 0;
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        let dir = file.is_dir();
        let raw = file.name()?.to_string();
        let path = if dir {
            raw.strip_suffix('/').ok_or(BAD)?
        } else {
            raw.as_str()
        };
        let mode = file.unix_mode().unwrap_or(0) & 0o170000;
        check(
            file.enclosed_name().is_some()
                && !file.encrypted()
                && (mode == 0 || mode == if dir { 0o040000 } else { 0o100000 }),
        )?;
        if path.starts_with("__MACOSX/") || path.ends_with(".DS_Store") {
            continue;
        }
        let path = path.strip_prefix(".minecraft/").unwrap_or(path);
        if dir && path == ".minecraft" {
            continue;
        }
        check(safe(path) && names.insert(path.to_lowercase()))?;
        if dir {
            continue;
        }
        let is_layout = (path.ends_with(".txt")
            || path.ends_with(studio::FILE)
            || path.ends_with(studio::FABRIC_FILE))
            && (path.starts_with("customization/") || path.contains("/customization/"));
        if !is_layout
            && !studio::media(path)
            && !matches!(path.rsplit('/').next(), Some("profile.json" | "menu.json"))
        {
            continue;
        }
        if is_layout {
            roots.insert(path.split_once("customization/").ok_or(BAD)?.0.to_owned());
        }
        let size = file.size();
        check(size <= limit(path))?;
        total += size;
        check(total <= LIMIT)?;
        let target = tmp.join(path);
        fs::create_dir_all(target.parent().ok_or(BAD)?)?;
        let mut out = File::create_new(target)?;
        check(std::io::copy(&mut file.take(size + 1), &mut out)? == size)?;
    }
    if let Ok(root) = locate(tmp) {
        return Ok(root);
    }
    if roots.len() == 1 {
        return Ok(tmp.join(roots.first().ok_or(EMPTY)?));
    }
    Err(EMPTY.into())
}
fn call(op: &str, src: &Path, dst: &Path) -> Result<Value> {
    match op {
        "inspect" => Ok(Bundle::open(src)?.info()),
        "export" => {
            let menu = Bundle::open(src)?;
            menu.export(dst)?;
            Ok(menu.info())
        }
        "import" => {
            let scratch = dst.with_extension("unpack");
            check(!scratch.try_exists()? && !dst.try_exists()?)?;
            let res = (|| {
                let root = if regular_dir(src) {
                    locate(src)?
                } else {
                    unpack(src, &scratch)?
                };
                let menu = Bundle::open(&root)?;
                menu.stage(dst)?;
                let mut info = Bundle::open(dst)?.info();
                info["partial"] = Value::Bool(menu.layout.partial);
                Ok(info)
            })();
            let _ = fs::remove_dir_all(scratch);
            if res.is_err() {
                let _ = fs::remove_dir_all(dst);
            }
            res
        }
        _ => Err(BAD.into()),
    }
}
pub fn request(op: &str, src: &Path, dst: &Path) -> Value {
    call(op, src, dst).unwrap_or_else(|e| json!({"error":if e.to_string()==EMPTY{EMPTY}else{BAD}}))
}
