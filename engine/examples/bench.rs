//! Engine-level speed benchmark used by `qa-audio/bench`.
//!   bench still  <project.json> <seconds> [width height]   -> ms for one Exact still
//!   bench export <project.json> <out.mp4> <cpu|hw> <fast|high|maximum> -> wall ms
use sl_envy_engine::{encoding::{Quality, Settings}, export::{start_export, ExportEvent, ExportRequest}, model::Project, preview};
use std::{path::PathBuf, sync::mpsc, time::Instant};

fn load(path: &str) -> Project {
    serde_json::from_str(&std::fs::read_to_string(path).expect("read project")).expect("parse project")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("still") => {
            let project = load(&args[2]);
            let at: f64 = args[3].parse().unwrap();
            let w = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(960);
            let h = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(540);
            // The app warms these probes when a project opens.
            if std::env::var_os("BENCH_COLD").is_none() { preview::warm_up(&project); }
            let began = Instant::now();
            let jpeg = preview::still_jpeg(&project, w, h, at).expect("still");
            if let Some(out) = std::env::var_os("BENCH_OUT") { std::fs::write(out, &jpeg).unwrap(); }
            println!("{{\"still_ms\":{},\"bytes\":{}}}", began.elapsed().as_millis(), jpeg.len());
        }
        Some("export") => {
            let project = load(&args[2]);
            let quality = match args[5].as_str() { "fast" => Quality::Fast, "high" => Quality::High, _ => Quality::Maximum };
            let request = ExportRequest { project, path: PathBuf::from(&args[3]), hardware: args[4] == "hw",
                settings: Settings { quality, ..Settings::default() } };
            let (tx, rx) = mpsc::channel();
            let began = Instant::now();
            let _cancel = start_export(request, tx);
            let mut encoder = String::new();
            let mut first_progress = None;
            for event in rx {
                match event {
                    ExportEvent::Encoding(e) => encoder = e.label().into(),
                    ExportEvent::Progress(p) if p > 0.0 && first_progress.is_none() => first_progress = Some(began.elapsed().as_millis()),
                    ExportEvent::Done(_) => {
                        println!("{{\"export_ms\":{},\"first_progress_ms\":{},\"encoder\":\"{encoder}\"}}",
                            began.elapsed().as_millis(), first_progress.unwrap_or(0));
                        return;
                    }
                    ExportEvent::Error(e) => { eprintln!("{e}"); std::process::exit(1); }
                    ExportEvent::Cancelled => std::process::exit(2),
                    _ => {}
                }
            }
        }
        _ => eprintln!("usage: bench still|export ..."),
    }
}
