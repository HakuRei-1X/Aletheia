//! Writes the preview/export sound for a project: `audiomix <project.json> <out.wav>`.
use sl_envy_engine::{media, model::Project, render};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let project: Project = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let job = render::prepare_audio(&project).unwrap();
    println!("{}", std::fs::read_to_string(&job.script).unwrap_or_default());
    let mut cmd = media::background_ffmpeg();
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]);
    render::add_audio_inputs(&mut cmd, &project);
    cmd.arg(media::graph_file_option()).arg(&job.script)
        .args(["-map", "[aout]", "-vn", "-ac", "2", "-ar", "48000", "-c:a", "pcm_s16le", "-f", "wav"]).arg(&a[2]);
    println!("{:?}", cmd);
    let out = cmd.output().unwrap();
    println!("status {} {}", out.status, String::from_utf8_lossy(&out.stderr));
}
