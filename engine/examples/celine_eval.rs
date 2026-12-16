//! Scores how well Céline turns plain wording into edits, following the app's own routing:
//! keyword workers first (`swarm::understand`), then the model planner, then the model's drafts.
//!   celine_eval <project.json> <assistant-dir> [cases.tsv]
//! cases.tsv lines: request <TAB> words that must appear <TAB> words that must not (both `|` separated).
use sl_envy_engine::{assistant::{self, infer_with_progress}, assistant_context::Context, model::{Lyric, Project},
    swarm::{self, Intent, Run, Tools}};

struct Quiet;
impl Tools for Quiet {
    fn dialogue(&mut self, _: &Project) -> Result<Vec<Lyric>, String> { Err("no whisper in the test".into()) }
    fn music(&mut self, _: &Project) -> Result<Vec<Lyric>, String> { Err("no whisper in the test".into()) }
    fn beats(&mut self, _: &Project) -> Result<Vec<f64>, String> { Ok((1..400).map(|i| i as f64 * 0.5).collect()) }
}

fn run_steps(project: &Project, steps: &[swarm::Step], seconds: f64) -> Vec<String> {
    let mut run = Run::new(project, seconds);
    steps.iter().map(|s| swarm::execute(s, &mut run, 0.0, &mut Quiet).unwrap_or_else(|e| format!("ERR {e}"))).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let project: Project = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let dir = std::path::PathBuf::from(&a[2]);
    let cases = a.get(3).map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or_else(|| include_str!("celine_cases.tsv").to_string());
    let ctx = Context::default();
    let (mut pass, mut total) = (0, 0);
    for line in cases.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let mut f = line.split('\t');
        let request = f.next().unwrap();
        let must: Vec<&str> = f.next().unwrap_or("").split('|').filter(|s| !s.is_empty()).collect();
        let not: Vec<&str> = f.next().unwrap_or("").split('|').filter(|s| !s.is_empty()).collect();
        let started = std::time::Instant::now();
        let lower = request.to_lowercase();
        // CELINE_MODEL_ONLY skips the keyword workers; CELINE_FORCE_PLANNER sends every edit through the planner.
        let intent = swarm::understand(request, &project, 0.0);
        let intent = if std::env::var("CELINE_MODEL_ONLY").is_ok() && matches!(intent, Intent::Plan(..)) { Intent::Llm } else { intent };
        let (via, outcome): (&str, Result<String, String>) = match intent {
            Intent::Plan(steps, seconds, _) => ("workers", Ok(run_steps(&project, &steps, seconds).join(" ; "))),
            Intent::Llm => {
                let speech = lower.contains("transcrib") || lower.contains("whisper");
                let worker_edit = ["beat", "ducking", "reframe", "promo", "speed ramp", "montage", "fades", "color grade", "neon edges", "close gaps"].iter().any(|k| assistant::mentions(request, k)) || std::env::var("CELINE_FORCE_PLANNER").is_ok();
                // Same as the app: an unusable plan falls back to the draft route.
                let planned = (worker_edit && !speech && !lower.ends_with('?')).then(|| assistant::worker_plan_with_context(request, &[], &project, 0.0, &ctx, &dir)
                        .map(|p| format!("{} => {}", p.summary, run_steps(&project, &p.steps, p.seconds).join(" ; ")))).and_then(|r| r.ok());
                if let Some(plan) = planned {
                    ("planner", Ok(plan))
                } else {
                    ("model", ctx.snapshot(request, &[], &project, 0.0, false)
                        .and_then(|d| infer_with_progress(d.to_string(), &dir, || {}))
                        .map(|ans| {
                            let edits: Vec<String> = ans.drafts.iter().flat_map(|d| d.edits.iter().map(|e| e.description())).collect();
                            format!("{} => [{}]", ans.reply.chars().take(80).collect::<String>(), edits.join(" ; "))
                        }))
                }
            }
            other => (match other { Intent::Greeting => "greeting", Intent::OffTopic => "off-topic", Intent::Refused(_) => "refused", Intent::Undo(_) => "undo", _ => "other" }, Ok(String::new())),
        };
        let scored = !must.is_empty();
        let (text, ok) = match outcome {
            Ok(t) => {
                let l = t.to_lowercase().replace(':', "");
                let has_edit = !(t.is_empty() || t.ends_with("=> []") || t.contains("=> \n") || via == "greeting" || via == "off-topic" || via == "refused");
                let ok = if must == ["@none"] { !has_edit && via != "undo" && via != "workers" }
                    else if must == ["@undo"] { via == "undo" }
                    else if must == ["@refuse"] { via == "refused" }
                    else if must == ["@ok"] { via != "refused" }
                    else { must.iter().all(|m| l.contains(&m.to_lowercase())) && !not.iter().any(|n| l.contains(&n.to_lowercase())) };
                (t, ok)
            }
            Err(e) => (format!("ERROR {e}"), false),
        };
        if scored { total += 1; if ok { pass += 1; } }
        println!("{} {:>6} ms [{}] {} | {}", if !scored { "INFO" } else if ok { "PASS" } else { "FAIL" }, started.elapsed().as_millis(), via, request, text.chars().take(260).collect::<String>());
    }
    println!("SCORE {pass}/{total}");
}
