//! Prints the live preview command for `graphprobe <project.json> <at>` and times it to the first frame.
use sl_envy_engine::{media, model::Project, render};
use std::{io::Read, process::Stdio, time::Instant};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let project: Project = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let at: f64 = a[2].parse().unwrap();
    let seeks = vec![None; project.clips.len()];
    let job = render::prepare_live_preview_seeking(&project, 960, 540, at, project.fps, &seeks).unwrap();
    println!("{}", std::fs::read_to_string(&job.script).unwrap());
    let mut cmd = media::background_ffmpeg();
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    render::add_preview_inputs_seeking(&mut cmd, &project, None, &seeks);
    cmd.arg(media::graph_file_option()).arg(&job.script).args(["-map", "[vout]", "-an", "-ss"]).arg(format!("{at:.6}"))
        .args(["-frames:v", "1", "-pix_fmt", "yuvj420p", "-c:v", "mjpeg", "-f", "image2pipe", "-"]);
    println!("{:?}", cmd);
    let t = Instant::now();
    let mut child = cmd.stdout(Stdio::piped()).spawn().unwrap();
    let mut buf = Vec::new(); child.stdout.take().unwrap().read_to_end(&mut buf).unwrap();
    println!("first frame {} bytes in {:?}", buf.len(), t.elapsed());
    if let Some(out) = a.get(3) { std::fs::write(out, &buf).unwrap(); }
}
