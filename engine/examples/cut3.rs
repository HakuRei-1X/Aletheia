//! Repro: `cut3 <base.json> <out-prefix> <split-at>...` applies each split and saves every step.
use sl_envy_engine::session::{Edit, Session};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut s = Session::open(a[1].clone().into()).unwrap();
    for (n, at) in a[3..].iter().enumerate() {
        let at: f64 = at.parse().unwrap();
        println!("split {at}: {:?}", s.apply(Edit::Split { at, snap_beats: false, beat_track: None }));
        let path = format!("{}-{}.json", a[2], n + 1);
        std::fs::write(&path, serde_json::to_string_pretty(&s.project).unwrap()).unwrap();
        for c in &s.project.clips { println!("  clip {:.3}-{:.3} at {:?} track {}", c.source_start, c.source_end, c.timeline_start, c.track); }
    }
}
