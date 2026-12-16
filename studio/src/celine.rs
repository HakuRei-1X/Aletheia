//! Céline in Studio: one chat turn through the engine's AI core (with its
//! safety gate), drafts held here until the user previews, keeps or drops them.
pub mod commands;
mod workspace;
mod inspector;
use serde::Serialize;
use sl_envy_engine::{assistant, celine_review::Check, feature_help::{self, Spotlight}, model::Project, safety, swarm};
use sl_envy_engine::assistant_context::{Context,Targets};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};

#[derive(Serialize)]
pub struct DraftView {
    pub step_numbers:Vec<usize>,
    pub group:u32,
    pub id: u32,
    pub title: String,
    pub lines: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub review: Vec<Check>,
}

#[derive(Serialize)]
pub struct Answer {
    pub reply: String,
    pub drafts: Vec<DraftView>,
    /// Something the page does itself: "undo" or "redo".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spotlight: Option<Spotlight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seek: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub matches: Vec<swarm::SpokenMatch>,
}

/// What Studio knows about Céline's AI: the saved settings and the bundled
/// runtime it found, if any.
/// `download` is the size of Céline's built-in model when the runtime is
/// here but the model is not (the installer leaves it out).
#[derive(Serialize, Clone)]
pub struct AiStatus { pub prefs: assistant::AiPrefs, pub found: Option<String>, pub download: Option<u64> }

fn status_with(
    prefs: assistant::AiPrefs,
    find_runtime: impl FnOnce(&str) -> Option<PathBuf>,
    find_engine: impl Fn(&str) -> Option<PathBuf>,
) -> AiStatus {
    let found = if prefs.ai_provider == 1 {
        find_engine(&prefs.ai_assistant_dir)
    } else {
        find_runtime(&prefs.ai_assistant_dir)
    }.map(|d| d.display().to_string());
    let download = (prefs.ai_provider == 0 && found.is_none() && find_engine(&prefs.ai_assistant_dir).is_some())
        .then_some(MODEL.2);
    AiStatus { prefs, found, download }
}

pub(crate) fn status_for(prefs: assistant::AiPrefs) -> AiStatus {
    status_with(prefs, assistant::find_runtime, assistant::find_engine)
}

pub fn status() -> AiStatus { status_for(assistant::ai_prefs()) }

/// Qwen2.5 1.5B Instruct, Q4_K_M, from Qwen's own repository at a pinned
/// revision: (file, revision, bytes, sha256). The same file 0.9.74 bundled.
const MODEL: (&str, &str, u64, &str) = ("qwen2.5-1.5b-instruct-q4_k_m.gguf", "91cad51170dc346986eccefdc2dd33a9da36ead9",
    1_117_320_736, "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e");

/// Downloads Céline's model into the runtime folder; returns the new status.
#[tauri::command]
pub async fn download_celine_model(app: AppHandle) -> Result<AiStatus, String> {
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let dir = assistant::find_engine(&assistant::ai_prefs().ai_assistant_dir)
            .ok_or("Céline's runtime is missing. Reinstall Aletheia to add it.")?;
        let (file, revision, bytes, sha) = MODEL;
        let url = format!("https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/{revision}/{file}");
        crate::whisper_models::fetch(&handle, "celine-download", "celine", &url, &dir.join("model.gguf"), bytes, sha)
    }).await.map_err(|e| e.to_string()).and_then(|r| r);
    let next = status();
    match result {
        Ok(()) => {
            let _ = app.emit("celine-download", crate::whisper_models::Progress::terminal("celine", MODEL.2, "done", None));
            let _ = app.emit("celine-status", &next);
            Ok(next)
        }
        Err(err) => {
            if err != crate::whisper_models::ALREADY_RUNNING {
                let stage = if err == crate::whisper_models::CANCELLED { "cancelled" } else { "error" };
                let _ = app.emit("celine-download", crate::whisper_models::Progress::terminal("celine", MODEL.2, stage, Some(err.clone())));
            }
            let _ = app.emit("celine-status", &next);
            Err(err)
        }
    }
}

/// Marks an error the UI answers with a "Set up Céline" button.
pub const SETUP: &str = "[setup] ";

pub fn step(app: &AppHandle, text: &str) {
    if sl_envy_engine::assistant::check_turn().is_err() { return; }
    if let Some(id) = sl_envy_engine::assistant::turn_id() {
        let _ = app.emit("celine-progress", (id, text));
    }
    let _ = app.emit("celine-step", text);
}

/// The workers' hands: Whisper and beat detection on this PC.
struct Hands<'a> { app: &'a AppHandle, job: &'a crate::speech::Job, selected_audio: Option<usize> }

impl swarm::Tools for Hands<'_> {
    fn dialogue(&mut self, project: &Project) -> Result<Vec<sl_envy_engine::model::Lyric>, String> {
        crate::speech::transcribe(sl_envy_engine::transcribe::AudioSource::Timeline(project.clone()), self.job, false)
    }
    fn music(&mut self, project: &Project) -> Result<Vec<sl_envy_engine::model::Lyric>, String> { crate::speech::music_lyrics(project, self.job, self.selected_audio) }
    fn beats(&mut self, project: &Project) -> Result<Vec<f64>, String> {
        let path = sl_envy_engine::beats::Source::active(project, None).map(|s| s.path.to_path_buf()).ok_or("There's no music to find beats in.")?;
        sl_envy_engine::beats::detect(&path)
    }
    fn working(&mut self, what: &str) { step(self.app, what); }
}

/// The outcome of one chat turn.
pub struct Turn {
    pub dependencies:Vec<sl_envy_engine::project_parts::Part>,
    pub targets:Targets,
    pub steps: Vec<swarm::Step>,
    pub reply: String,
    pub drafts: Vec<assistant::Drafted>,
    pub action: Option<String>,
    pub spotlight: Option<Spotlight>,
    pub review: Vec<Check>,
    pub seek: Option<f64>,
    pub matches: Vec<swarm::SpokenMatch>,
}

fn plain(reply: impl Into<String>) -> Turn {
    Turn { dependencies:vec![], targets:Targets::default(), steps: Vec::new(), reply: reply.into(), drafts: Vec::new(), action: None, spotlight: None, review: Vec::new(), seek: None, matches: Vec::new() }
}

fn guidance(request: &str) -> Option<Turn> {
    if !feature_help::wants_guidance(request) { return None; }
    let feature = feature_help::find(request)?;
    Some(Turn { spotlight: feature.studio_spotlight(), ..plain(feature.studio_help()) })
}

/// One chat turn. Requests the workers understand (transcribe the music,
/// caption the video, cut to the beat, change the look…) run for real; the
/// rest goes to the language model.
pub fn ask(app: &AppHandle, job: &crate::speech::Job, request: &str, history: &[String], project: &Project, playhead: f64, context: &Context, options:&commands::Options) -> Result<Turn, String> {
    let (selected_clip,selected_audio)=(context.clip(),context.audio());
    if let Some(concern) = safety::screen_request(request) { return Ok(plain(concern.message())); }
    // A user may explicitly opt out of command shortcuts. The same guarded
    // model call and draft validation apply in both chat windows.
    if let Some((_, body)) = request.split_once(':').filter(|(p,_)|p.trim().eq_ignore_ascii_case("ai")) {
        let request=body.trim();
        if request.is_empty() { return Ok(plain("After AI: describe the edit you want the model to draft.")); }
        if let Some(concern) = safety::screen_request(request) { return Ok(plain(concern.message())); }
        return ask_model(app, request, history, project, playhead, job, context);
    }
    let lower=request.to_lowercase();
    let command=direct_command(&lower);
    // Match only exact, affirmative button requests before asking which edit to undo.
    if let Some(turn)=commands::route(command,project,playhead,context,options)?{return Ok(turn)}
    if let Some(turn)=inspector::route(command,request,project,context.selection)? {return Ok(turn)}
    if let Some(turn)=workspace::route(command,request,project)? {return Ok(turn)}
    if let Some(question)=assistant::clarify_target(request) {return Ok(plain(question));}
    if command=="generate captions" {
        if options.busy{return Err("Wait for the current media job to finish.".into())}
        if selected_audio.is_none() {
            if let Some(question)=sl_envy_engine::transcribe::lyrics_source_question(project,false) {return Ok(plain(question));}
        }
        return work(app,job,vec![swarm::Step::MusicLyrics],0.,"Generate captions",project,playhead,None,selected_audio,Targets::default());
    }
    if let Some(answer) = swarm::answer_clip_question(request, project, playhead, selected_clip) {
        return Ok(plain(answer));
    }
    let intent = swarm::understand(request, project, playhead);
    if let swarm::Intent::Project(ref question) = intent {
        return Ok(plain(swarm::answer_project(question, project, playhead, selected_clip)));
    }
    let searching_speech = swarm::asks_for_speech(request) &&
        matches!(&intent, swarm::Intent::Plan(steps, _, _) if matches!(steps.last(), Some(swarm::Step::Search(_))));
    if !searching_speech {
        if let Some(turn) = guidance(request) { return Ok(turn); }
    }
    if feature_help::general_help(request) {
        return Ok(plain(abilities()));
    }
    match intent {
        swarm::Intent::Greeting => return Ok(plain("Hi, I'm Céline. Tell me an edit, like “write the lyrics from my music”, “add captions”, “cut on the beat” or “make it black and white”. I'll show a draft first, and nothing changes until you keep it.")),
        swarm::Intent::Undo(redo) => return Ok(Turn {
            action: Some(if redo { "redo" } else { "undo" }.into()),
            ..plain(if redo { "Redoing the last edit." } else { "Undoing the last edit." })
        }),
        swarm::Intent::Project(_) => unreachable!("project questions handled before feature guidance"),
        swarm::Intent::OffTopic => return Ok(plain(swarm::OFF_TOPIC)),
        swarm::Intent::Refused(concern) => return Ok(plain(concern.message())),
        swarm::Intent::Plan(mut steps, seconds, summary) => {
            let targets=context.bind_steps_for(request,project,&mut steps)?;
            targets.relative_volume(request,project,&mut steps)?;
            if matches!(steps.as_slice(),[swarm::Step::MusicLyrics]) && targets.track.is_none() && !targets.main_song && selected_audio.is_none() {
                if let Some(question)=sl_envy_engine::transcribe::lyrics_source_question(project,false) {return Ok(plain(question));}
            }
            let mut summary=summary;
            if let Some(level)=steps.iter().find_map(|step|match step {
                swarm::Step::MusicVolume(value)=>Some(*value), _=>None
            }) {
                if let Some(name)=targets.track.map(|i|format!("audio track {}",i+1))
                    .or_else(||targets.main_song.then(||"main song".to_owned())) {
                    let label=format!("{name} volume {:.0}%",level*100.);
                    summary=summary.split(", ").map(|part|if part.starts_with("music volume "){label.as_str()}else{part})
                        .collect::<Vec<_>>().join(", ");
                }
            }
            return work(app, job, steps, seconds, &summary, project, playhead, None,
                if targets.main_song { None } else { selected_audio },targets);
        }
        swarm::Intent::Llm => {}
    }
    ask_model(app, request, history, project, playhead, job, context)
}

/// Things Céline does by pressing the app's own buttons: (the action's name in
/// the action search, what she says).
pub(super) fn direct_command(t:&str)->&str {
    // Only direct requests can press a button. A mention inside a question,
    // negation or longer edit must never trigger a project action.
    let mut command=t.trim_matches(|c:char| c.is_whitespace() || matches!(c,'.'|'!'|'?'));
    for prefix in ["céline, ","celine, ","please ","can you ","could you ","would you ","can u ","please "] {
        if let Some(rest)=command.strip_prefix(prefix){ command=rest.trim_start(); }
    }
    for suffix in [" please"," for me"," now"] {command=command.trim_end_matches(suffix);}
    command
}

/// What Céline can do, in answer to "what can you do?".
fn abilities() -> &'static str {
    "I can help you find tools, answer questions about a clip, or draft an edit for you to review. Try “Show me where the render queue is”, “How long is clip 1?”, “Add captions”, or “Cut on the beat”."
}

/// Tells the user what is about to happen, then does it step by step.
fn work(app: &AppHandle, job: &crate::speech::Job, steps: Vec<swarm::Step>, seconds: f64, summary: &str, project: &Project, playhead: f64, model: Option<&str>, selected_audio: Option<usize>, targets:Targets) -> Result<Turn, String> {
    let origin=model.unwrap_or("Built-in edit");
    step(app, &if model.is_some() { summary.to_string() } else { format!("{origin} · {summary}") });
    let mut run = swarm::Run::new(project, seconds);
    let mut trace=sl_envy_engine::project_parts::Trace::new(project);
    let mut hands = Hands { app, job, selected_audio };
    let mut lines = Vec::new();
    let mut failure: Option<String> = None;
    for step in &steps {
        sl_envy_engine::assistant::check_turn()?;
        if model.is_some() { sl_envy_engine::worker_plan::Plan::check_next(step,&run.draft)?; }
        match targets.execute(step, &mut run, playhead, &mut hands) {
            Ok(line) => { trace.record(&run.draft); step_done(app, &line); lines.push(line); }
            Err(why) if model.is_some() => return Err(why),
            Err(why) => { failure = Some(why); break; }
        }
    }
    if failure.is_none() && matches!(steps.last(), Some(swarm::Step::Search(_) | swarm::Step::Seek(_))) {
        let reply = lines.pop().unwrap_or_default();
        return Ok(Turn { seek: run.seek, matches: run.matches, ..plain(reply) });
    }
    let changed = serde_json::to_vec(&run.draft).ok() != serde_json::to_vec(project).ok();
    if model.is_some() {
        if !project.clips.is_empty() && run.draft.clips.is_empty() {
            return Err("The proposed edit would remove all footage.".into());
        }
        let reply = if changed { format!("{summary}. Preview before keeping.") }
            else { lines.join(", ") };
        let drafts = if changed {
            vec![assistant::Drafted {writes:trace.finish(),title:capitalise(summary),lines,project:run.draft}]
        } else {vec![]};
        return Ok(Turn { targets,steps, drafts, review:run.review, ..plain(reply) });
    }
    let music = matches!(steps.as_slice(), [swarm::Step::MusicLyrics]);
    let reply = match (&failure, changed) {
        (None, true) if matches!(steps.as_slice(), [swarm::Step::ReflowLyrics(_)]) => {
            let example = run.draft.lyrics.iter().take(4).map(|l|l.text.as_str()).collect::<Vec<_>>().join(" / ");
            lines.push(example);
            format!("Built-in edit · {} lines became {}. I estimated the new timings within each original line. Preview before keeping.",project.lyrics.len(),run.draft.lyrics.len())
        }
        (None, true) if music => {
            let source = match selected_audio {
                Some(index) => format!("audio track {}", index + 1),
                None if project.song.is_some() => match project.song.as_ref().and_then(|p| p.file_name()) {
                    Some(name) => format!("the main song ({})", name.to_string_lossy()),
                    None => "the main song".to_owned(),
                },
                None => "the audio track".to_owned(),
            };
            let count = run.draft.lyrics.len();
            lines = run.draft.lyrics.iter().take(5)
                .map(|cue| format!("{:.2}–{:.2}s · {}", cue.start, cue.end, cue.text))
                .collect();
            if count > 5 { lines.push(format!("{} more lines", count - 5)); }
            let keep = if project.lyrics.is_empty() { "Keep adds them to Lyrics." }
                else { "Keep replaces your current lyrics. You can undo it." };
            format!("Whisper heard {count} timed {} on {source}. Check the words and timing in Preview. {keep}",
                if count == 1 { "line" } else { "lines" })
        }
        (None, true) => format!("Built-in edit · {summary}. Preview or Keep the draft below."),
        (None, false) => format!("I checked, and nothing needed changing: {}.", lines.last().cloned().unwrap_or_else(|| summary.into())),
        (Some(why), true) => format!("I got part of the way, then stopped: {why}. Here's what I did manage."),
        (Some(why), false) => format!("I couldn't do that: {why}."),
    };
    let drafts = if changed { vec![assistant::Drafted {writes:trace.finish(), title: if music { "Whisper · recorded lyrics".into() } else { capitalise(summary) }, lines, project: run.draft }] } else { Vec::new() };
    Ok(Turn { targets,steps, drafts, review: run.review, ..plain(reply) })
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

fn step_done(app: &AppHandle, text: &str) { step(app, &format!("Done: {text}")); }

fn ask_model(app: &AppHandle, request: &str, history: &[String], project: &Project, playhead: f64, job:&crate::speech::Job, context:&Context)
    -> Result<Turn, String> {
    if let Some(question)=assistant::clarify_target(request) {return Ok(plain(question));}
    let prefs = assistant::ai_prefs();
    let backend = prefs.backend();
    let dir = if backend.kind == 1 { assistant::find_engine(&prefs.ai_assistant_dir) } else { assistant::find_runtime(&prefs.ai_assistant_dir) };
    if backend.kind == 0 && dir.is_none() && assistant::find_engine(&prefs.ai_assistant_dir).is_some() {
        return Err(format!("{SETUP}Céline AI isn't installed. You can still ask for direct edits like “split at 2s” or “make captions bold”. Download Céline AI (1.1 GB) to use the rest."));
    }
    if backend.kind != 2 && dir.is_none() {
        return Err(format!("{SETUP}I need a model to interpret that. You can still ask for direct edits like “split at 2s” or “make captions bold”. Choose Set up Céline and select the folder with llama-completion.exe and model.gguf, or connect an AI server."));
    }
    assistant::set_backend(backend.clone());
    step(app, &match backend.kind { 2 => "Asking your AI server", 1 => "Asking your model", _ => "Asking my local model" }.to_string());
    let dir = dir.unwrap_or_else(|| PathBuf::from("assistant"));
    let origin = if backend.kind == 2 { "AI server" } else { "Local model" };
    let explicit=request.split_once(':').filter(|(prefix,_)|prefix.trim().eq_ignore_ascii_case("plan")).map(|(_,s)|s.trim());
    let lower=request.to_lowercase();
    let worker_edit = matches!(swarm::understand(request, project, playhead),swarm::Intent::Plan(..))
        || ["beat","ducking","reframe","promo","speed ramp","montage","fades","color grade","neon edges","close gaps"].iter().any(|key|assistant::mentions(request,key));
    let speech=lower.contains("transcrib") || swarm::recorded_lyrics(request) || lower.contains("whisper");
    if explicit.is_some() || (worker_edit && !speech && sl_envy_engine::reflow::requested(request).is_none()
        && !lower.contains("original lyrics") && !lower.ends_with('?')) {
        match assistant::worker_plan_with_context(explicit.unwrap_or(request),history,project,playhead,context,&dir) {
            Ok(plan)=>{
                if plan.steps.is_empty(){return Ok(plain(plan.summary.clone()));}
                step(app,"Checking the plan against your project");
                return work(app,job,plan.steps,plan.seconds,&plan.summary,project,playhead,Some(origin),context.audio(),context.targets_for(request,project)?);
            }
            // A "plan:" request asked for exactly this route, so say why it failed. Otherwise
            // the model's plan was unusable, and a draft you can review is better than an error.
            Err(e) if explicit.is_some() => return Err(e),
            Err(_) => {}
        }
    }
    let mut steps = Vec::new();
    let answer = assistant::chat_with_context(request, history, project, playhead, Some(&dir), context, &mut |p,o| {
        step(app,&format!("Whisper · {}",o.description()));
        steps.push(swarm::Step::MusicLyrics);
        crate::speech::planned(p,job,context.audio(),o)
    })?;
    step(app, "Checking the drafts against your project");
    Ok(Turn { steps, drafts:answer.1, ..plain(answer.0) })
}

#[cfg(test)]
mod routing_tests {
    use super::*;
    #[test]
    fn direct_commands_require_an_affirmative_request(){
        for request in ["don't start over","do not save project","what does save as mean?",
            "i didn't ask for fullscreen","never open settings","why did you detect beats?"]{
            assert!(commands::ui_action(direct_command(request)).is_none(),"{request}");
        }
        for (request,action) in [("can you please save my project?","Save project"),
            ("open the inspector","Inspector"),
            ("go to the end","Go to end"),("start over","New project")]{
            assert_eq!(commands::ui_action(direct_command(request)),Some(action));
        }
    }

    #[test]
    fn status_flips_to_ready_right_after_download_without_restart() {
        let dir = std::env::temp_dir().join(format!("aletheia-celine-status-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("llama-completion.exe"), b"exe").unwrap();

        let dir_str = dir.display().to_string();
        let prefs = assistant::AiPrefs {
            ai_provider: 0,
            ai_assistant_dir: dir_str.clone(),
            ..Default::default()
        };
        let only_dir_runtime = |chosen: &str| {
            let p = PathBuf::from(chosen);
            assistant::is_runtime(&p).then_some(p)
        };
        let only_dir_engine = |chosen: &str| {
            let p = PathBuf::from(chosen);
            p.join("llama-completion.exe").is_file().then_some(p)
        };

        let before = status_with(prefs.clone(), only_dir_runtime, only_dir_engine);
        assert!(before.found.is_none());
        assert_eq!(before.download, Some(MODEL.2));

        let part = dir.join("model.gguf.part");
        std::fs::write(&part, b"verified-model").unwrap();
        crate::whisper_models::replace_file(&part, &dir.join("model.gguf")).unwrap();

        let after_isolated = status_with(prefs.clone(), only_dir_runtime, only_dir_engine);
        assert_eq!(after_isolated.found.as_deref(), Some(dir_str.as_str()));
        assert!(after_isolated.download.is_none());

        let after_real = status_for(prefs);
        assert_eq!(after_real.found.as_deref(), Some(dir_str.as_str()));
        assert!(after_real.download.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn status_for_custom_gguf_provider_checks_engine() {
        let dir = std::env::temp_dir().join(format!("aletheia-celine-engine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("llama-completion.exe"), b"exe").unwrap();

        let dir_str = dir.display().to_string();
        let prefs = assistant::AiPrefs {
            ai_provider: 1,
            ai_assistant_dir: dir_str.clone(),
            ..Default::default()
        };
        let st = status_for(prefs);
        assert_eq!(st.found.as_deref(), Some(dir_str.as_str()));
        assert!(st.download.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
