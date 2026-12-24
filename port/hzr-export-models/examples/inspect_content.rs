use std::{fs::File, io::Read};
fn main() {
    for path in std::env::args().skip(1) {
        let mut archive = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut scan = hzr_export_models::content::Scan::default();
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            let name = f.name().unwrap().into_owned();
            let Some(binary) = name.strip_suffix(".class") else {
                continue;
            };
            let mut bytes = vec![];
            f.by_ref()
                .take(256 * 1024 + 1)
                .read_to_end(&mut bytes)
                .unwrap();
            scan.scan(binary, &bytes);
        }
        let t = scan.finish();
        println!("{} foods {} bowls {} colors {:?} size {:?} layers {} surfaces {:?} owners {:?} entities {:?}",path,t.foods.len(),t.foods.values().filter(|f|f.bowl).count(),t.colors,t.sizes,t.layers.len(),t.surfaces,t.model_owners,t.creatures);
        println!(
            "templates {:?} sprites {:?} drinks {:?}",
            t.templates,
            t.sprites,
            t.foods
                .iter()
                .filter(|(_, f)| f.drink)
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        );
        println!(
            "processing surfaces {:?} tools {:?}",
            t.surface_main_hand_only, t.tools
        );
        for (key, layer) in &t.layers {
            println!(
                "{} {:?}",
                key,
                layer["children"]
                    .as_object()
                    .map(|c| c.keys().collect::<Vec<_>>())
            );
        }
    }
}
