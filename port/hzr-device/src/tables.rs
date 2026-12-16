//! Generate `ship.hzr3`'s tables from the player's own `client.jar`.
//!
//! Every exporter command writes into the directory it is given, using the
//! same relative paths the shipped bundle had, so a single output root is all
//! the wiring needs. The commands are the ones `hzr-export` documents; the
//! group crates are the library form of the exporter's helper binaries.

use std::path::{Path, PathBuf};

/// Commands that produce one of the 38 tables, in logical progress order.
pub const COMMANDS: [&str; 28] = [
    "block-tags",
    "damage-tags",
    "damage-types",
    "damage-catalog",
    "player-float-ids",
    "entity-types",
    "attributes",
    "biome-parameters",
    "command-registries-full",
    "landing-definitions",
    "block-states",
    "registries",
    "shape-tables",
    "render-definitions",
    "datafix-tables",
    "entity-models",
    "worldgen-blocks",
    "model-states",
    "shapes",
    "structure-blocks",
    "commands",
    "items",
    "gameplay-compact",
    "block-behaviours",
    "creative-inventory",
    "mob-data",
    "occlusion-index",
    "prepare-stamp",
];

/// Run every table command with `out` as the resource root.
pub fn generate(client_jar: &Path, out: &Path) -> Result<(), String> {
    generate_with_progress(client_jar, out, &|_, _| {})
}

/// Report completed logical tables on the caller, even for concurrent jobs.
pub fn generate_with_progress(
    client_jar: &Path,
    out: &Path,
    progress: &dyn Fn(usize, usize),
) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let session = hzr_export_shapes::Session::new(client_jar);
    let total = COMMANDS.len();
    progress(0, total);
    let start = std::time::Instant::now();
    let mut done = 0;
    let report = |done: &mut usize, count: usize| {
        for _ in 0..count {
            *done += 1;
            progress(*done, total);
        }
    };
    let paths = [
        "block-tags",
        "damage-tags",
        "damage-types",
        "damage-catalog",
    ]
    .map(|name| target(name, out).to_string_lossy().into_owned());
    hzr_export::export_metadata(
        &client_jar.to_string_lossy(),
        paths.each_ref().map(String::as_str),
    )?;
    eprintln!("hzr-export metadata {:?}", start.elapsed());
    report(&mut done, 4);
    let pair = std::time::Instant::now();
    hzr_export_entity::write_pair(
        client_jar,
        &target("entity-types", out),
        &target("attributes", out),
    )?;
    eprintln!("hzr-export entities {:?}", pair.elapsed());
    report(&mut done, 2);

    // Immutable inputs are shared between at most two jobs at a time.
    // Defer shape corrections until all consumers have released the original.
    let jobs: Vec<_> = COMMANDS[4..]
        .iter()
        .copied()
        .filter(|name| {
            !matches!(
                *name,
                "entity-types" | "attributes" | "shapes" | "prepare-stamp"
            )
        })
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let execute = |name: &str| -> Result<(), String> {
        let now = std::time::Instant::now();
        let file = target(name, out);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        session
            .enter(|| run(name, client_jar, &file))
            .map_err(|e| format!("{name}: {e}"))?;
        eprintln!("hzr-export {name} {:?}", now.elapsed());
        Ok(())
    };
    let work = || -> Result<bool, String> {
        use std::sync::atomic::Ordering::Relaxed;
        let Some(name) = jobs.get(next.fetch_add(1, Relaxed)) else {
            return Ok(false);
        };
        if let Err(err) = execute(name) {
            next.store(jobs.len(), Relaxed);
            return Err(err);
        }
        Ok(true)
    };
    std::thread::scope(|scope| -> Result<(), String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut workers = Vec::new();
        for id in 0..2 {
            let tx = tx.clone();
            let worker = std::thread::Builder::new()
                .name(format!("hzr-tables-{id}"))
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, move || -> Result<(), String> {
                    while work()? {
                        if tx.send(()).is_err() {
                            break;
                        }
                    }
                    Ok(())
                });
            if let Ok(handle) = worker {
                workers.push(handle);
            }
        }
        drop(tx);
        if workers.is_empty() {
            while work()? {
                report(&mut done, 1);
            }
        }
        for () in rx {
            report(&mut done, 1);
        }
        for worker in workers {
            worker.join().map_err(|_| "table worker panicked")??;
        }
        Ok(())
    })?;
    let finish = std::time::Instant::now();
    session.finish(out)?;
    eprintln!("hzr-export refine and write shapes {:?}", finish.elapsed());
    report(&mut done, 1);
    run("prepare-stamp", client_jar, &target("prepare-stamp", out))?;
    report(&mut done, 1);
    eprintln!("hzr-export all {:?}", start.elapsed());
    Ok(())
}

/// File-writing commands take their own path; the rest take the resource root
/// and write their fixed relative names into it.
fn target(command: &str, out: &Path) -> PathBuf {
    let file = match command {
        "block-tags" => Some("block-tags.json"),
        "damage-tags" => Some("damage-tags.json"),
        "damage-types" => Some("damage-types.json"),
        "damage-catalog" => Some("damage-catalog.json"),
        "player-float-ids" => Some("player-float-ids.json"),
        "entity-types" => Some("entity-types.json"),
        "attributes" => Some("attributes.json"),
        "render-definitions" => Some("render-definitions.json"),
        "entity-models" => Some("entity-models.json"),
        "items" => Some("items.json"),
        "gameplay-compact" => Some("_shared/gameplay.compact.json"),
        "block-behaviours" => Some("block-behaviours.json"),
        "creative-inventory" => Some("creative-inventory.json"),
        "mob-data" => Some("mob-data.json"),
        "occlusion-index" => Some("_shared/occlusion.index"),
        "prepare-stamp" => Some("horizon-prepare.json"),
        _ => None,
    };
    match file {
        Some(rel) => out.join(rel),
        None => out.to_path_buf(),
    }
}

fn run(command: &str, client_jar: &Path, out: &Path) -> Result<(), String> {
    let args = vec![
        command.to_string(),
        client_jar.to_string_lossy().into_owned(),
        out.to_string_lossy().into_owned(),
    ];
    match command {
        "block-behaviours" => hzr_export_behaviour::run(&args),
        "landing-definitions" | "block-states" | "shape-tables" => hzr_export_blocks::run(&args),
        "shapes" => hzr_export_shapes::run(&args),
        "structure-blocks" => hzr_export_structure::run(&args),
        "registries" | "command-registries" | "command-registries-full" => {
            hzr_export_registries::run(&args)
        }
        "commands" => hzr_export_commands::run(&args),
        "items" => hzr_export_items::run(&args),
        "gameplay-compact" => hzr_export_gameplay::run(&args),
        "creative-inventory" => hzr_export_creative::run(&args),
        "render-definitions" => hzr_export_render::run(&args),
        "mob-data" => hzr_export_mob::run(&args),
        "entity-types" | "attributes" => hzr_export_entity::run(&args),
        "model-states" | "entity-models" => hzr_export_models::run(&args),
        "biome-parameters" | "worldgen-blocks" | "datafix-tables" => hzr_export_world::run(&args),
        _ => match hzr_export::run_light(&args) {
            Some(result) => result,
            None => Err(format!("unknown exporter command {command}")),
        },
    }
}
