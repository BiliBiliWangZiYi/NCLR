use hzr_fabric_runtime::Host;
use hzr_java_runtime::{Classes, Limits, Method, Vm, timezone};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::atomic::{AtomicU64, Ordering}};

fn find_gson_jar() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("GSON_JAR") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let home = std::env::var("HOME").ok()?;
    for base in [
        format!("{home}/.gradle/caches/modules-2/files-2.1/com.google.code.gson/gson"),
        format!("{home}/.m2/repository/com/google/code/gson/gson"),
    ] {
        if let Some(jar) = find_jar(Path::new(&base), 0) {
            return Some(jar);
        }
    }
    None
}

fn find_jar(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth > 4 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(jar) = find_jar(&path, depth + 1) {
                return Some(jar);
            }
        } else if path.extension().is_some_and(|ext| ext == "jar") {
            return Some(path);
        }
    }
    None
}

fn compile_guest() -> Option<PathBuf> {
    static NEXT_GUEST: AtomicU64 = AtomicU64::new(0);
    let jar = find_gson_jar()?;
    let root = std::env::temp_dir().join(format!(
        "hzr-gson-guest-{}-{}",
        std::process::id(),
        NEXT_GUEST.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).ok()?;
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/GsonGuest.java");
    let status = Command::new("javac")
        .arg("-encoding")
        .arg("UTF-8")
        .arg("-cp")
        .arg(&jar)
        .arg("-d")
        .arg(&root)
        .arg(&source)
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    Some(root)
}

fn load_guest(root: &Path) -> (Host, Vm) {
    let mut classes = Classes::default();
    for entry in fs::read_dir(root).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "class") {
            classes.insert(&fs::read(&path).unwrap()).unwrap();
        }
    }
    let limits = Limits {
        instructions: 40_000_000,
        objects: 200_000,
        bytes: 64 * 1024 * 1024,
        depth: 128,
    };
    let mut vm = Vm::new(classes, limits);
    vm.set_timezone(timezone::for_id("Asia/Shanghai"));
    (Host::default(), vm)
}

#[test]
fn gson_guest_matches_reference_behavior() {
    let Some(root) = compile_guest() else {
        eprintln!("skipping Gson guest test: javac or Gson jar unavailable");
        return;
    };
    let (mut host, mut vm) = load_guest(&root);
    let value = vm
        .call_static(
            &mut host,
            &Method::new("GsonGuest", "main", "()Ljava/lang/String;"),
            &[],
        )
        .unwrap();
    let actual = vm.text(value).unwrap().to_owned();
    let expected = include_str!("gson_expected.txt").trim_end_matches('\n');
    assert_eq!(actual, expected);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn gson_guest_matches_java_in_new_york_timezone() {
    let Some(root) = compile_guest() else {
        eprintln!("skipping Gson guest test: javac or Gson jar unavailable");
        return;
    };
    let Some(jar) = find_gson_jar() else {
        eprintln!("skipping Gson guest test: Gson jar unavailable");
        return;
    };
    let classpath = std::env::join_paths([root.as_path(), jar.as_path()]).unwrap();
    let output = Command::new("java")
        .arg("-Dstdout.encoding=UTF-8")
        .arg("-Duser.timezone=America/New_York")
        .arg("-cp")
        .arg(classpath)
        .arg("GsonGuest")
        .output()
        .unwrap();
    assert!(output.status.success());
    let expected = String::from_utf8(output.stdout).unwrap();
    let (mut host, mut vm) = load_guest(&root);
    vm.set_timezone(timezone::for_id("America/New_York"));
    let value = vm
        .call_static(
            &mut host,
            &Method::new("GsonGuest", "main", "()Ljava/lang/String;"),
            &[],
        )
        .unwrap();
    let actual = vm.text(value).unwrap().to_owned();
    assert_eq!(actual, expected);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn gson_guest_enforces_bounded_limits() {
    let Some(root) = compile_guest() else {
        eprintln!("skipping Gson guest test: javac or Gson jar unavailable");
        return;
    };
    let (mut host, mut vm) = load_guest(&root);
    let value = vm
        .call_static(
            &mut host,
            &Method::new("GsonGuest", "limits", "()Ljava/lang/String;"),
            &[],
        )
        .unwrap();
    let actual = vm.text(value).unwrap().to_owned();
    assert_eq!(actual, "JsonSyntaxException|JsonSyntaxException|JsonIOException|JsonSyntaxException|JsonIOException|JsonIOException|JsonSyntaxException|MalformedJsonException");
    let _ = fs::remove_dir_all(&root);
}
