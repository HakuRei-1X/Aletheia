//! `holdprobe <project.json>`: mean brightness of frames 28..40 from continuous playback vs a seek.
use sl_envy_engine::{model::Project, preview};
fn mean(jpeg: &[u8]) -> f64 {
    let dir = std::env::temp_dir().join("holdprobe"); let _ = std::fs::create_dir_all(&dir);
    let f = dir.join("f.jpg"); std::fs::write(&f, jpeg).unwrap();
    let out = std::process::Command::new("ffmpeg").args(["-v","error","-i"]).arg(&f).args(["-vf","format=gray,scale=1:1","-f","rawvideo","-"]).output().unwrap();
    out.stdout.first().copied().unwrap_or(0) as f64
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p: Project = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let mut s = preview::Stream::start(&p, 320, 180, 0.0, 30.0).unwrap();
    let mut played = Vec::new();
    for _ in 0..41 { match s.next_jpeg() { Ok(Some(j)) => played.push(j), _ => break } }
    for n in 28..41usize {
        let seek = preview::still_jpeg(&p, 320, 180, n as f64 / 30.0).unwrap();
        println!("frame {n}: played {:>5.1} seek {:>5.1}", played.get(n).map_or(-1.0, |j| mean(j)), mean(&seek));
    }
}
