//! Builds a project the way dropping files into the app does: `mkproject <out.json> <video>...`.
use sl_envy_engine::{import, model::Project};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let paths: Vec<std::path::PathBuf> = a[2..].iter().map(Into::into).collect();
    let (items, errors) = import::prepare(&paths, 0.0);
    let mut p = Project::default();
    let added = import::add(&mut p, items);
    std::fs::write(&a[1], serde_json::to_string_pretty(&p).unwrap()).unwrap();
    println!("added {added} errors {errors:?}");
}
