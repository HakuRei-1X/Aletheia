//! Prints the export inputs and the audio part of the graph: `showcmd <project.json>`.
use sl_envy_engine::{model::Project, render};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut p: Project = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    render::coalesce_cuts(&mut p);
    let mut cmd = std::process::Command::new("ffmpeg");
    render::add_inputs(&mut cmd, &p);
    let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().into()).collect();
    println!("ARGS: {}", args.join(" "));
    let mut n = 0;
    for (i, arg) in args.iter().enumerate() { if arg == "-i" { println!("input {n}: {}", args[i + 1]); n += 1; } }
    let job = render::prepare(&p, render::RenderTarget::Export, true).unwrap();
    std::fs::copy(&job.script, "D:/AletheiaBench/edit1/graph.txt").unwrap();
    for line in std::fs::read_to_string(&job.script).unwrap().split(";\n") {
        if line.contains(":a]") || line.contains("sound") || line.contains("aout") || line.contains("music") { println!("{}", &line[..line.len().min(260)]); }
    }
}
