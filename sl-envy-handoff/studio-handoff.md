# Aletheia handoff

## Status updates for Rei

When asked for status, include the current version, completed checklist rows
out of the total and the percentage, then speed compared with each of the
previous three releases on identical tasks and the current AI abilities.
Call out regressions, measurement variability and untested comparisons.
Separate checklist completion from time or difficulty. Keep this format
for future updates.

## Current goal · Céline extension · 2026-12-12

The user expanded the Studio goal after 0.9.38. Continue from the
[additional rows in PARITY.md](../PARITY.md#active-goal-extension-for-céline--2026-12-12)
and [Céline plan and acceptance checks](../CELINE-GOAL.md). The original 101
Classic checks passed. The expanded goal is open. The readiness entry
below is historical. Keep Exact playback and the existing visual design.

Next, extend [the command inventory](../COMMANDS.md) to recovery and other page controls. Continue
investigating 1440p120 playback drops. Cover every user-facing Studio command,
portable CPU-only operation and editing quality against Sol and Sonnet.
The plan records the measured routing failures, relevant files, remaining
work and verification criteria.

## Aletheia 1.0.0 · 2026-12-15

Released on GitHub (tag v1.0.0; 0.9.75 was never published, its work ships here). Codex's playback and Whisper work (below) plus:

- Crash safety (`studio/src/crash.rs`, `CrashDialog.svelte`): a panic hook writes `crashes/crash-<unix>.txt` in the data folder (newest 20 kept) with a stable code `ALE-XXXXXX` (FNV hash of place and message without digits) and tells the window, which offers Copy error details, Force close (`force_close`: try_lock the session, recovery sync, exit) and Keep working. Window errors (`error`, non-string `unhandledrejection`) go through `record_crash`. `last_crash` shows an unseen report on the next launch ("closed unexpectedly", Open Recovery). The window sends `heartbeat(visible)` every 2 s; 20 s without one while visible opens a native rfd box "Aletheia is not responding" (Yes exits). Release now builds with `panic = "unwind"` (was abort) so a failed background task is reported while the editor keeps running. `ALETHEIA_TEST_PANIC` panics a background thread after 8 s (test hook).
- `process_job::contain_children` is now called first in `main`: Aletheia and every helper share one kill-on-close job, so helpers show under Aletheia in Task Manager and never outlive it. The update installer, rundll32 (browser) and Explorer start with `spawn_outside` (CREATE_BREAKAWAY_FROM_JOB, falls back to a normal start).
- Terms of use (`TERMS.md`, the NSIS licence page, installed beside the exe) and `CONTRIBUTING.md` (contributors also license Rei to relicense, including paid versions).
- Website v18 (`outputs/aletheia-v18-deploy`): `version.js` fills the version from the GitHub releases/latest API.

- Installer 393 MB instead of 1.5 GB: Céline's model (Qwen2.5 1.5B Instruct Q4_K_M, 1,117,320,736 bytes) is no longer bundled. `celine::download_celine_model` fetches it from Qwen/Qwen2.5-1.5B-Instruct-GGUF at revision 91cad511… into the runtime folder as `assistant/model.gguf`, checked by SHA-256 (`whisper_models::fetch` is the shared verified download). `AiStatus.download` is set when the runtime is here without the model; Céline's panel and settings then show "Céline AI isn't installed" (`CelineInstall.svelte`) and her status reads "AI not installed". Direct edits still work. Updates from 0.9.74 keep the bundled model: Tauri's /UPDATE mode installs over the old files without uninstalling. A full uninstall deletes the downloaded model and Whisper models (`studio/nsis-hooks.nsh`).
- Updates are manual only: a newer release lights a green download arrow in the title bar; the card opens only from that arrow (or Settings → Check for updates). Later closes the card; the arrow stays.
- Security: an API key is only sent over https, or http to this PC (`assistant::key_safe_url`). Céline's AI-server requests and the lyric check use Windows' own curl by full path (`media::system_curl`). The update installers of older versions are deleted at the next check.
- Lyrics: DTW word times are corrected by 0.12 s (measured lag); the default lead-in for new settings is 0.10 s. The first word no longer splits off from its line; sound tags such as "(soft music)" are removed.
- Playback: a video file whose picture ends before its stated length is padded to the timeline end; the direct movie path hands over to the engine when the file ends early.
- Git history: the 12 early commits with a personal email were rewritten to the GitHub no-reply address and force-pushed (main, studio-0.9, tags v0.9.71–v0.9.74).

- A private render copy joins contiguous pieces of the same source for preview, mixing and export. Timeline splits remain selectable and undoable. Gaps, fades at cuts, speed changes, source changes, timed speed ranges and keyed clips keep separate boundaries.
- On a blank tail, audio advances the playhead without a picture decoder. A caption-only seek preserves the frame grid and ASS timestamps. A seek to the end of a video-only edit keeps the last frame.
- Undo retires stale mixes, frame probes and pre-roll. FFmpeg preview helpers share a 2 GiB Windows job limit when assignment succeeds. This excludes WebView2, GPU memory, export and AI. Escape stops playback. A stalled movie falls back after 3.5 seconds, and a stuck preview stops after 12 seconds without progress.
- Céline uses the user's alignment and lead-in for newly generated lines. New settings default to 250 ms. Saved preferences and existing captions stay intact. Music transcription retries up to 30 seconds of a missing opening when a gap of at least eight seconds contains signal. A silent file produces no captions. The original two MP3 files were unavailable. The bundled Small model recovered a controlled quiet opening at 1 s and a louder phrase at 28 s, and kept a silent intro empty.
- The four-cut test measured median Play to first advancing timecode over six runs per build. Versions 0.9.72, 0.9.73, 0.9.74 and 0.9.75 took 1,208, 1,319, 1,227.5 and 352 ms respectively. All used the same clip, audio fixture, two captions and FFmpeg. This measures startup only. One 0.9.75 run took 1,051 ms.
- Two Windows passes through the 100-cut project resumed playback on all 20 Undo/Redo attempts, with a median of 364 ms. One monitored pass peaked at 290.6 MiB sampled FFmpeg working set. The original whole-PC lockup was not deliberately reproduced.
- Verification passed 181 engine tests, 14 extra FFmpeg and Windows integration checks, 78 Studio tests, 80 Classic tests and 49 UI tests. Svelte reported zero errors and warnings. All six pages opened in the extracted build. Verified the executable and 85 bundled resources against the build. No in-place install on Rei's PC.

## Aletheia 0.9.74 · 2026-12-14

- Updates (`studio/src/updater.rs`, `UpdateNotice.svelte`): once a day (Settings → Interface → "Check for updates once a day", on by default; "Check for updates" forces it) the app reads https://api.github.com/repos/HakuRei-1X/Aletheia/releases/latest, takes the `Aletheia-Setup.exe` asset and its GitHub `digest` (falls back to the SHA-256 line in the notes), downloads with curl into `data_dir()/updates`, checks SHA-256 with certutil, autosaves the project (`history.sync(true)`) and runs the installer with `/P /UPDATE /R` (passive, relaunches). Portable copies (no `uninstall.exe` beside the exe) only open the release page. "Later" mutes that version for the daily check. `ALETHEIA_UPDATE_FEED` (https or file URL) is a test hook. Tested end to end with a fake 0.9.99 file feed.
- Deliver presets named by limits, no brands: 1080p · 287 MB / 1080p · 1 GB / 1080p · 100 MB / Phone · 72 MB (ids unchanged).
- Build caches and `studio/runtime-bundle` live on `D:\AletheiaBuild` behind junctions.

## Aletheia 0.9.73 · 2026-12-14

Fixes from a user report on 0.9.72, plus a complete installer.
- Black preview / stalled Play after adding long clips: `preview::clip_frames` (frame counts for concat stand-ins) decoded the whole clip synchronously when a still or Play needed it (25.6 s for a 2-minute 144 fps HEVC clip). Stills and Play now only use counts the warm-up already made (`count: false`); the warm-up runs one at a time at idle priority (`media::idle_priority`), on the GPU decoder first (same count) with a CPU fallback.
- Sound: preview FFmpeg leaves two cores free (`media::filter_threads`).
- Library: the Medal place lists from the Medal folder itself (`library::medal_root`, not just `Clips`), and skips `Thumbnails`, dot folders, `Temp` and `thumbnail-*` posters.
- Lyrics → "Write lyrics yourself": paste lines, then Tap along (Next line / Enter as each line starts) or Spread evenly (on beats when detected); `set_lyrics` replaces the lyrics as one undoable step. No AI.
- Settings → Whisper: Download Medium / Large v3 Turbo / Large v3 (`whisper_models.rs`): curl from whisper.cpp's Hugging Face repo at a pinned revision, SHA-256 checked with certutil, into the speech folder.
- Installer now carries `assistant` (llama.cpp + Qwen2.5 1.5B), `speech` (whisper.cpp + Small), `foreground-ai` (CLIPSeg + ONNX Runtime) and `licenses` via `studio/tauri.runtime.conf.json` (files in ignored `studio/runtime-bundle/`, from `D:\SlEnvyOfflineBuild\runtime`). NSIS compression is zlib for the large models.

## Aletheia 0.9.72 · 2026-12-14

Preview engine speed, measured in the real app at 1080p (Play 2 s, Pause, Play again), 0.9.71 with the PATH static FFmpeg vs 0.9.72 installed:
- Play after pause: 1.0–2.1 s → 4–7 ms. `player::Player::preroll` starts the playback stream while paused (called from the Viewer when a settled frame arrives) and `play` takes it when project (Arc pointer), time, size and rate match.
- Pause to sharp frame: tilt-shift 7.6 s → about 0.6 s; glow + tilt-shift + VHS + echo 8.7 s → about 1.6 s.
- Tilt-shift: per-pixel `blend` expression (98 ms/frame) → mask drawn once + `maskedmerge` (<1 ms).
- Grain and VHS: `effects::noise_plate` (one noise frame, window chosen by timestamp, `grainmerge`) replaces frame-counting `noise`, so clip seeking works with them on. The look changes slightly.
- `effects::merge_rgb_runs` joins neighbouring `format=gbrp…format=yuv420p` sections; preview FFmpeg uses up to 16 filter threads (`media::filter_threads`).
- Auto enhance (`normalize` smoothing 24) now counts in `render::preview_history`; before, a seeked frame could differ from export.
- The installer ships the gyan.dev FFmpeg 9.1 shared build beside the exe (`studio/tauri.ffmpeg.conf.json`, files in ignored `studio/ffmpeg-bundle/`); it starts in about 50 ms against about 1 s for the 228 MB static build. Installer 70 MB.
- `engine/examples/fxcost.rs` times each effect's chain per frame.
- Look → Overview has a Canvas choice (Landscape 16:9, Vertical 9:16, Square 1:1, Portrait 4:5); Deliver's "Portrait 9:16" is now "Vertical 9:16".
- Tested: engine and studio unit tests, the ignored pixel test `clip_seeks_render_the_same_pixels_as_a_full_decode` with grain, VHS, echo, auto enhance, S-curve and fade, installer install/verify/uninstall.

## Aletheia 0.9.71 · 2026-12-14

First public GitHub release (repository renamed to `HakuRei-1X/Aletheia`; the web lookup user agent and NOTICE point there). Contains the speed work below. Built with the path remaps from `build_studio.cmd`: the exe, installer and uninstaller contain no user name or local folder strings. Checked: `--follow-up`, `--frame-style`, `--lyric-phrasing` on the built exe, and a silent install, version and hash check, and uninstall of the NSIS setup in a temporary folder. Unsigned. FFmpeg is not bundled. 0.9.70 exes moved to `outputs/old`.

## Speed work on 0.9.70 (no version bump) · 2026-12-14

- **Exact stills and Play no longer decode clips from the start of the file.** `render::clip_seek_points` and `preview::clip_seeks` let each clip input start about 0.25 s before the frame it needs (`-ss X -noaccurate_seek -itsoffset X`, so timestamps match a plain input). The clip's first-frame PTS is probed once (`clip_origin`) and replaces STARTPTS, so every kept frame keeps its timestamp. In a concatenated timeline, clips that end before the frame become black stand-ins with the same frame count (`clip_frames`, probed once), because `concat` places the next clip from the frame count; their frames are trimmed off right after `concat`. Positioned (overlay) clips are seeked directly. Excluded: grain, echo, VHS, speed ranges, AI mattes. Motion blur keeps a 1 s history; otherwise 3 frames.
- **Pixel proof:** ignored test `clip_seeks_render_the_same_pixels_as_a_full_decode` (preview.rs) compares seeked and full-decode stills byte for byte on concat, positioned, single trimmed, motion-blur and looks projects, near every cut. Two failures it caught are fixed: a seeked earlier concat clip shifted later clips, and the last two frames before a cut.
- **Warm-up:** `Frames::set_project` probes the clip origins, frame counts and FFmpeg options on a background thread.
- **Export:** hardware encoders are probed in parallel and the answer is kept for the session.
- **FFmpeg launch cost:** a fresh static FFmpeg (228 MB) takes about 0.85–1 s to start on this PC on every launch; a shared-DLL build (Gyan 9.1 shared, winget `Gyan.FFmpeg.Shared`) takes about 40–60 ms after its first launch. The app uses whichever FFmpeg is beside it or on PATH; shipping a shared build is a packaging decision.
- **Release exe paths:** Rust embeds source paths (the builder's user folder). `build_studio.cmd` now remaps them; the clean build was not checked yet.
- **Measured** (`qa-audio/bench`, `bench.mjs` through the app's own commands, 960×540 Exact stills, 8 uncached times, medians, same static FFmpeg beside each build): 1080p60 single trimmed clip 2.19–2.77 s on 0.9.67–0.9.70, 0.48 s now (0.46 s with the shared FFmpeg); three-clip cut project 10.6–11.2 s on 0.9.69–0.9.70, 0.74 s now. Scrub (native draft) unchanged at about 90 ms. Play start 1.0 s, 0.18 s with the shared FFmpeg.
- **Checked:** engine 172 tests plus the pixel test, Studio 73, UI 47/47, svelte-check 0/0, built-app `--follow-up`, `--frame-style` and `--lyric-phrasing`.
- **Not checked:** 4K, HEVC and effects benchmarks across builds (paused), export wall time, hardware decode, playback frame drops, Céline latency.

## Aletheia 0.9.61 · 2026-12-14

- **Frame style is real now** (Codex built the UI in 6cd6878; this adds the engine). `Project.frame` is `FrameStyle { crop, blurred, blur }` in `engine/src/model.rs`: crop is "fit", "fill" or a ratio like "4:3"; the default is not saved. `Edit::Frame` (validated, one Undo step) lives in `session.rs`, and the frame rides in `Part::Format`.
- **One graph draws it.** `render.rs` `frame_plan` adds the crop and, for a blurred background, splits each clip: an enlarged copy blurred at quarter size sits under the fitted picture (`overlay`). Preview and export share it. Chroma-keyed clips keep the old black padding (known gap).
- **Exact only.** A non-default frame turns off direct play (`exact.rs`) and native draft frames (`native_draft.rs`).
- **UI:** the Frame style panel in Look and Deliver edits the project; the "preview only" wording is gone. The blur slider commits on release so a drag is one Undo step.
- **Céline's empty state** now cycles five clicky gestures (scrub, cut, snap, trim, keep) in `EmptyScene.svelte`; still when motion is off.
- **Checked:** engine 170 tests, Studio 73, UI 47/47, svelte-check 0/0. A real ffmpeg render test proves a 4:3 red picture leaves black sides by default and red sides when blurred. `tests/studio-frame-style.mjs` (smoke `--frame-style`, fixture `qa-audio/frame-style.json`) passes in the built app. `--stop`, `--worker-plan` (use `commands.json`, not `audio.json`) and `--follow-up` pass.
- **Not checked:** a real export run through the app's export queue, speed against earlier builds, hardware encoders, the other Codex GUI commits visually, or Céline controlling Frame style by text (no command yet).

## Aletheia 0.9.60 · 2026-12-14

Céline no longer writes lyrics or songs (Rei, 2026-12-14: she only operates
the app by text). The original-lyrics branch in `infer_with_progress` is gone.
A model "lyrics" classification now returns `NO_LYRIC_WRITING`, the prompt says
she does not write lyrics, `add_lyric` is removed from `assistant.schema.json`,
and `resolve_drafts` drops any draft that still contains `Edit::AddLyric`.
The enum variant stays because Classic's `src/assistant.rs` matches on it.
Still supported: Whisper transcription of existing audio ("write the lyrics
from my music" means transcribe), reflowing and styling existing lines.

Real model on this PC: "Write a four-line original chorus…" now gets the
redirect with no draft, and "Change the lyric text color to red" still drafts
the change. Engine 166 passed, Studio 73 passed. Windows (isolated profiles):
`--stop` passed with the resident server (219 ms main, 327 ms pop-out) and
without it (about 110 ms), `--worker-plan`, `--follow-up`, `--workspace-tabs`
and the installer install, import and uninstall passed. `tests/studio-stop.mjs`
now asks a non-lyric question and no longer requires a `llama-completion`
process. No leftover `llama-server` or `aletheia` process after any run.

Codex's commit `3b24dbc` ("Simplify Céline and editor controls, refine tab
motion", Celine.svelte, App.svelte, app.css, PageTabs.svelte, new
EditorIcon.svelte and `tests/studio-ui-motion.mjs`) landed during this work
and is included in the 0.9.59 and 0.9.60 builds. Only `--workspace-tabs` and
the Stop/follow-up flows exercised it here. `tests/studio-ui-motion.mjs` and
a visual review were not run. The ordering of that GUI work was not confirmed
as finished.

## Aletheia 0.9.59 · 2026-12-14

Checklist unchanged at 113/117 (96.6%). This release is about local AI
speed and three Céline routing fixes. Céline is a text interface for using
and editing the app. She is not a lyric writer (Rei, 2026-12-14). The old
original-lyrics path in `assistant.rs` (SYSTEM prompt, `songwriting` branch)
is still present and should be removed or disabled once Rei confirms.

New `engine/src/local_server.rs` keeps one `llama-server.exe` loaded between
turns. It binds 127.0.0.1 with a per-session key, talks plain HTTP from Rust
and sits in a kill-on-close job object. `run_prompt` tries it first and falls
back to the old one-shot `llama-completion.exe` on any failure except Stop.
It looks for `<runtime>/server/llama-server.exe`, then
`%LOCALAPPDATA%\Sl-Envy Native\llama-server\`. Built from llama.cpp b13171
(CPU x64, downloaded from github.com/ggml-org, hash not verified). The
server is NOT shipped in the installer or offline pack. A clean install uses
the slow path until it is packaged. Redistribution terms are unchecked.

Measured through the app's own code path on this PC (24 logical CPUs, tiny
15-token reply, same model): 2,395–2,450 ms per call before, first server
call about 2,450 ms, repeat calls 410–460 ms (about 5.5x). Longer replies
gain less. A full real turn was not timed. Stop ended a long generation in
308 ms and the next call worked. Killing the editor removed the server in
about 270 ms. No leftover process after any run.

Fixes in `assistant.rs`/`studio/src/celine.rs`: "beat", "fades" and similar
workers match whole words, so "make it upbeat" no longer goes to the beat
planner. The Whisper lead-in parser ignores "in 2 minutes" and accepts "lead
of 2". Server calls retry without a schema only when the error is about the
format, so a wrong key or dead server no longer waits up to 8 minutes.

Tests: engine 165 passed, Studio 73 passed (default). Windows (isolated
profiles): installer install, import with and without FFmpeg and uninstall
passed. `--worker-plan` passed with and without the server, `--follow-up`
and `--workspace-tabs` passed. `--commands` and `--model-speech` fail the
same way on 0.9.58, so they are fixture problems, not regressions
(`--commands`: "Select the lyric lines again"; `--model-speech` heard "siren
wailing" instead of "blue bird"). `tests/studio-stop.mjs` looks for a
`llama-completion` process, so it fails with the server (it also asks for
original lyrics). Use the new ignored engine test
`stop_ends_a_resident_server_turn_and_the_server_stays_usable` until the
script is rewritten. Not run: scrub and 1440p120 playback comparison, the
other `studio-*.mjs` checks, hardware export. Unsigned. FFmpeg and AI
runtimes remain separate.

## Aletheia 0.9.57 · 2026-12-13

113/117 done (96.6%). Three partial and one missing. All 348 default
tests passed. 67 ignored. Svelte check passed. The file and Deliver
inventory adds 31 direct button and list requests. Project names, SRT
imports, six sizes, fractional fps and the combined 1440p120 preset
can be previewed and kept. Configured hardware encoding uses automatic
selection and fallback. No change to the layout or appearance.

Windows tests/studio-workspace-commands.mjs verified all 31 dispatch
labels, the Autosaves and Rename dialogs, five destinations, three quality
levels, five bitrate choices, the hardware preference, blocked actions,
a CPU H.264/AAC export, native SRT import, output presets and undo.
Queue mutations have unit coverage for confirmation and stale rows.
The tests did not cancel or retry a real job or quit the user's editor.
Repeated direct commands, beat detection, local model, chat pop-out,
audio follow-ups and lyric grouping. Installed and removed a temporary
NSIS build and checked icons and import with and without FFmpeg.
Both outputs are unsigned. Media and AI dependencies remain separate.

Four alternating runs per version, 24 forward seeks and 24 uncached
jumps each. The source for the seek test was 720p24 at a requested
640×360. Playback used four 3.5-second samples of clean 1440p120 H.264.
FPS uses WebView2 total frames minus drops per second, median of runs.
See tests/scrub-0.9.57.json and tests/playback-0.9.57.json.

| Version | Forward ms | Jump ms | FPS | Drops | Start ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0.9.54 | 1.45 | 13.70 | 119.82 | 2 | 419.2 |
| 0.9.55 | 1.50 | 14.00 | 119.96 | 0 | 433.5 |
| 0.9.56 | 1.40 | 14.40 | 119.68 | 2 | 412.2 |
| 0.9.57 | 1.35 | 15.50 | 119.99 | 0 | 406.6 |

No playback code changed. Run variation, longer sessions and layered projects
remain important. These samples cannot establish a general speed ceiling.

## Aletheia 0.9.56 · 2026-12-13

113/117 done (96.6%). Three partial and one missing. 342 default tests
passed, 67 ignored. Svelte check passed. The action-search audit covers
57 labels and eight additional selection commands. The exact user
requests use built-in shortcuts. Join clips, Cinematic bars and Detect
beats now wait for Keep. Undo edit and Redo edit use editor history.
The full command audit, portable AI, model comparison and live report
delivery remain open.

Windows tests/studio-commands.mjs verified all 39 UI dispatch names
without activating file operations. The composer exercised Preview,
Keep, Undo and Redo. Project tests covered stale bars after split,
join, clip layers, mute, detach, multi-line review, merge, locks, beat
detection and beat cuts. Real local inference, selected-clip targeting,
step reversal, lyric grouping, volume, pop-out and spotlight checks passed.
Tested setup, import with and without FFmpeg, uninstall and both icons.
Unsigned portable and NSIS builds. FFmpeg and AI runtimes remain separate.

Four alternating runs per version, 24 forward seeks (20 hits) and
24 uncached jumps per build. A separate playback test used a clean
2560×1440 H.264 120 fps clip for four 3.5-second samples per build.
FPS uses WebView2 total frames minus drops per second, median of runs.
This does not measure the physical display, effects or long projects.
See tests/scrub-0.9.56.json and tests/playback-0.9.56.json.

| Version | Forward ms | Jump ms | FPS | Drops | Start ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0.9.53 | 1.65 | 15.45 | 120.01 | 0 | 419.9 |
| 0.9.54 | 1.50 | 16.00 | 119.98 | 0 | 420.4 |
| 0.9.55 | 1.50 | 14.50 | 120.01 | 0 | 416.3 |
| 0.9.56 | 1.40 | 16.40 | 120.00 | 0 | 417.6 |

No playback changes. Versus .55 the forward median fell 6.7%, while jumps
took 13.1% longer. These differences may reflect run variability. This
comparison shows no new 20% gain or general performance ceiling.

## Aletheia 0.9.55 · 2026-12-13

113/117 done (96.6%). Three partial and one missing. 337 default tests
passed. Windows tests/studio-audio-follow-up.mjs covers main song and
separate track volume, changing selection, clip mute and speed, timing,
limits, Preview, Undo and a stale proposal after Split. Repeated the
pop-out, numbered reversal, real local-model and lyric grouping checks.
Installer and portable icon resources, installation, import, and removal
passed. Both builds are unsigned. FFmpeg and AI runtimes remain separate.

Follow-ups are explicit built-in controls on the focused proposal. A
relative follow-up adjusts gain by ten percentage points or speed by a
factor of 1.25 in either direction. Exact values accept whole percentages
and clip speeds rounded to hundredths. Unsupported or mixed targets need
clarification. Steps affecting linked sections cannot be reversed separately.

Four alternating runs per build, 24 forward seeks and 24 uncached jumps.
Forward and jump medians in milliseconds were 1.70 and 15.60 (.52), 1.75
and 16.75 (.53), 1.70 and 16.35 (.54), 1.80 and 15.60 (.55). All had 20
forward cache hits. No playback changes. See tests/scrub-0.9.55.json.

## Aletheia 0.9.54 · 2026-12-13

112/117 done (95.7%). Céline records the project sections actually changed
by each edit in a combined worker or chat proposal. Use “undo #1.2” to
preview restoring step 2 of kept draft 1. Whole drafts retain their IDs.
Read-only Review gets no number. Steps touching overlapping or linked
sections require a new edit or a whole-draft reversal. Variations beyond
caption sizing and preset looks still need work.

335 default tests passed. Windows tests/studio-worker-plan.mjs exercised
the installed local model, kept a mute plus volume change and restored
only the volume. tests/studio-follow-up.mjs exercised displayed IDs,
caption sizing, pop-out, reversal, manual rename, Undo and Redo.
Also checked lyric grouping, real Whisper, install, import, uninstall and
both Windows icon sets. Unsigned. FFmpeg and model runtimes are separate.

Four alternating runs with 24 forward seeks and 24 jumps per build in
tests/scrub-0.9.54.json. Forward and uncached jump medians in milliseconds
were 11.00 and 19.75 (.51), 1.65 and 14.95 (.52), 1.90 and 14.85 (.53),
1.75 and 15.85 (.54). Jumps were 6.7% slower than .53 and forward seeks
took 7.9% less time. No playback changes. These tests do not measure FPS.

## Aletheia 0.9.53 · 2026-12-13

112/117 complete (95.7%). Follow-ups remain partial. Numbered drafts
support caption resizing, alternative caption styles and video looks, and
previewable reversals by draft ID or kept order. “Undo the second one”
means the second kept edit in this project session. “Undo #2” identifies
the displayed proposal. Plain Undo uses editor history. Recent proposals
and kept entries are bounded to 16 each. Conflicts and lost checkpoints
prevent stale reversals. Unsupported changes require clarification.

333 default tests passed. Windows tests/studio-follow-up.mjs verified a
caption revision and alternative in the pop-out, a second kept edit, a
manual rename, a proposed reversal, Keep in the editor, and ordinary Undo.
Verified local-model grading, clip targeting, lyric grouping, cancellation,
installation, import with FFmpeg and uninstall. The unsigned installer
still needs external FFmpeg and separate model runtimes.

Four alternating runs per version, 24 forward seeks and 24 uncached jumps
each. See tests/scrub-0.9.53.json. Forward and jump medians in milliseconds
were 10.20 and 19.40 (.50), 10.80 and 18.20 (.51), 1.80 and 15.30 (.52),
1.60 and 16.90 (.53). Both .52 and .53 had 20 forward cache hits. Jumps
were 10.5% slower than .52. No playback changes or sustained FPS claim.

## Aletheia 0.9.52 · 2026-12-13

112/117 done (95.7%). Four partial and one missing. 328 default tests passed.
Céline rechecks affected sections when the answer arrives and again at
Preview and Keep. Windows tests preserved a manual rename and FPS change
through Keep and Undo and rejected conflicts with clip splits. Review
targets expire when the timeline changes. Conflicts are section-level.

The user requested at least 20% less scrub latency. The first encoder-only
trial measured 20.7% across 24 seeks per build, then 14.8% across 48.
Added a single adjacent frame on the existing native draft thread after
a short forward move, within the existing cache limit. No FFmpeg speculation.
The final comparison alternated four versions for eight runs each, 48 forward
seeks and 48 uncached jumps per version. Source 1280×720 at 24 fps, requests
640×360. Timed request to WebView2 frame event. See tests/studio-scrub-latency.mjs
and tests/scrub-0.9.52.csv for the order and raw milliseconds.

| Version | Forward median | Forward p90 | Uncached jumps median | Settled median |
| --- | ---: | ---: | ---: | ---: |
| 0.9.49 | 9.35 | 11.2 | 16.00 | 50.35 |
| 0.9.50 | 9.45 | 16.4 | 17.50 | 45.40 |
| 0.9.51 | 9.65 | 20.4 | 17.90 | 46.65 |
| 0.9.52 | 1.35 | 8.2 | 15.05 | 41.65 |

40/48 forward cache hits on .52, zero on earlier builds. Forward median
fell 86.0% versus .51. Jumps fell 15.9%. General seek and playback gains
cannot be inferred from forward cache hits. In tests/studio-prefetch.mjs
a predicted JPEG matched the uncached frame byte for byte and differed
from its neighbor. Four native frames differed from Exact by 0.53–0.55
RGB levels on average. One separate four-sample speed check tied at 8 ms
and failed its strict faster-than test, then passed at 6 vs 9 ms. No claim
of a ceiling or sustained 1440p120 performance.

## Aletheia 0.9.51 · 2026-12-13

111/117 done (94.9%). Five partial and one missing. 323 default tests
passed. Verified a real local model with a combined mute and volume change,
then muting only the selected middle clip with the playhead on clip one.
Checked Keep, Undo, rejection of the wrong target and unexpected actions,
and a follow-up with the previous kept ID. The six-word lyric cue split
into three pairs with the local model and two groups of three with the
built-in Impact shortcut. Internal timings remain estimates. Also checked
help, Review, pop-out, Stop, Windows setup, import and all six icon sizes.
FFmpeg and the AI runtimes remain separate. Both release files are unsigned.

Median 640×360 scrub frame latency across 12 seeks per build, two passes
in opposite order on native-scrub.json with tests/studio-scrub-latency.mjs,
was 11.65 ms (.48), 10.85 (.49), 10.65 (.50), 10.60 (.51). Overlapping
ranges and no playback code changes. These results do not establish an
FPS gain. Continue testing 1440p120 separately.

## Aletheia 0.9.50 · 2026-12-13

Solid #271A29 icon background. Preserved the original A, play symbol and border. Verified rendered pixels, six Windows icon sizes in both executables, temporary install, import and uninstall. All 316 default tests passed. No playback changes.

## Aletheia 0.9.49 · 2026-12-13

Studio is now Aletheia. The source stays in studio/ on studio-0.9. The
Cargo binary is aletheia.exe. Publish Aletheia-0.9.N.exe and
Aletheia-0.9.N-Setup.exe. Keep the existing app identifier, project formats,
protocols, storage locations and preferences. Old NSIS installations
registered under Sl-Envy Studio may remain listed separately.
Classic is unchanged. The icon source is studio/ui/public/aletheia.svg.
Run the Tauri icon command with that SVG and an output directory, then
copy icon.ico and icon.png to studio/icons. The NSIS installer and
uninstaller use icon.ico too. See [branding checks](../PARITY.md#aletheia-0949).
316 default tests passed. Continue project context and selected targets.

## Studio 0.9.48 · 2026-12-13

[Informal requests and playback comparison](../PARITY.md#informal-editing-requests-in-0948).
110/117 done (94.0%). Six partial and one missing. 316 default tests passed.
Verified unprefixed creative requests on the real model, draft Preview,
Keep and Undo, target clarification, negated commands, prior worker plan
and lyrics tests. Classic retains its prior quick fallback. Studio passes
unmatched requests to the guarded model. The two short 1440p120 samples
dropped no frames, but 0.9.45 also had a clean run. Keep investigating
compositor cadence and sustained playback. Continue CELINE-GOAL step 5.

## Studio 0.9.47 · 2026-12-13

[Worker plan results](../PARITY.md#model-worker-plans-in-0947).
109/117 done (93.2%). Seven partial, one missing. 313 default tests passed.
Use AI: plan: to force model worker selection. Studio runs validated plans on
a draft and supplies review checks. One Keep and one Undo cover all steps.
The local model muted clip 1 and set music to 40% in the same draft. A
loopback test rejected invalid IDs, unknown actions, an excessive fade
after a valid mute and unexpected ducking. No playback code changed.
Continue steps 4 and 5 in CELINE-GOAL.md. Model access to shared workers
does not establish command coverage or quality against Sonnet or Sol.

## Studio 0.9.46 · 2026-12-13

[Cancellation and seek results](../PARITY.md#céline-cancellation-in-0946).
108/117 done (92.3%). Two missing and seven partial. Stop in either chat
cancels one turn, including local inference, HTTP transport or its private
Whisper job. Progress carries the turn ID. Reject stale cancellation and
ignore late replies. The current executor publishes only complete drafts.
309 default tests passed. Verified temporary install, launch, import with
and without FFmpeg and uninstall. The 3.72 MiB unsigned setup includes the
static loader. FFmpeg, AI and Whisper assets remain separate. No playback
changes. Continue validated worker plans and investigate 1440p120 drops.

## Studio 0.9.45 · 2026-12-13

[Measurements and limitations](../PARITY.md#medal-playback-and-model-transcription-in-0945).
107/117 done. Three missing and seven partial. Both Céline clients now
run model-requested transcriptions with explicit source and options. Studio
verified 17 recorded cues, cancellation and Undo. Continue step 2 for
general model plans. 306 default tests passed.

High-rate HEVC Medal footage exceeded the old direct playback threshold.
Clean clips now retain source cadence, including with a prepared audio
mix. A 1080p recording went from 60 canvas draws/s at 656 × 368 in .44
to 105 video callbacks/s at 1920 × 1080 in .45. Keep testing the separate
1440p120 stutter seen on .44 and .45 and the slower composited path.
The 100× request remains open. Unsigned portable and NSIS outputs verified
and replaced .44. FFmpeg and AI runtimes are separate.

## Studio 0.9.44 · 2026-12-13

[Preview measurements](../PARITY.md#preview-latency-in-0944). Native settled
stills, sharper scrubbing and 48 ms settle delay. Keep the opening frame
above 60 fps on the shared renderer. Retire reader resources before playback.
Median clean seek improved from 1565 to 50.4 ms for 720p, with a single
1440p120 comparison of 2536.4 to 225 ms. Zero reported drops across three
direct and one prepared 1440p120 samples. Caption rendering still needs
work. Profile graph setup and FFmpeg font initialization. The 100× target
remains open. Céline unchanged. 106/117 complete. Continue model work.

303 default tests plus four extra media tests passed. Verified the x64
installer, loader, FFmpeg dependency and uninstall. Outputs replaced .43.
Unsigned, FFmpeg and AI runtimes separate.
- Sl-Envy-Studio-0.9.44.exe SHA-256 B9C7844D4C217F5AE04B85FEFB2E1AC9AA32C5F29791B910FD672F24D3008A4B
- installer/Sl-Envy-Studio-0.9.44-Setup.exe SHA-256 B102C224738D6617CB8BB15FB4595B03499F2C874D3880EDB0EB9ED23FE54DBF

## Studio 0.9.43 · 2026-12-13

106/117 done (90.6%), seven partial, four missing. Original Classic rows
remain complete. Read [the tests and timing limits](../PARITY.md#high-frame-rates-and-lyric-phrasing-in-0943).
Continue the model worker integration in CELINE-GOAL.md. Do not promote
Studio to default while the expanded requirements remain open.

Deliver → Original → 2560 × 1440 · 120 fps. Best Auto peaks around 95 Mbps
and the 4× option caps at 240 Mbps. Clean compatible high-rate clips can
play directly. For edits, use Preview settings → Prepare Exact preview.
This renders a temporary MP4 with sound at project settings. Changes clear
it. The 120 fps fixture yielded 119.68 callbacks/s direct and 119.70
prepared, zero dropped frames on each. The captioned temporary video was
121.3 Mbps. On this PC live caption playback submitted 99.68 frames/s
at 656 × 368. Prior .40/.41/.42 measured 30.25/29.98/29.96 canvas draws/s.
Use the raw samples and measurement caveats in PARITY.md for status updates.

The two lyric Impact corrections now reflow a six-word cue to two groups
of three without adding a hit. AI: requests use the configured model path.
The installed local model chose 2 for a pairs request, which produced
three phrases. Preview, Keep and Undo passed. A separate local songwriting
request returned one draft. Quick commands and confirmations still use
templates. The model has 20 edit types and the shared planner has 34 steps.

301 default tests passed. The x64 installer verified install, static loader,
the expected missing-FFmpeg message, successful import with FFmpeg on PATH
and clean uninstall. Release outputs are unsigned. FFmpeg, Whisper and
model runtimes remain separate. Previous release files were replaced.
- Sl-Envy-Studio-0.9.43.exe SHA-256 73CAE5D9841216AF155EF6E35D2ABABBB603DD3C92995D5A9D5C12A05917E5D0
- installer/Sl-Envy-Studio-0.9.43-Setup.exe SHA-256 618916DF8CE357F24504A8D6F41804F4EC138B69265BECC0531501F5C83E4707

## Studio 0.9.42 · 2026-12-12

Rei picked Cuberto’s droplet lift for the tabs and requested simple motion.
Keep the normal tab visible during a drag, one brief bounce and a subtle
highlight on the chosen panel. The old glossy shape and floating labels are
gone. Preview volume, scale, play, pause and suggestions now have short
feedback on interaction. Keep motion out of the video and timeline.
Read [the references and checks](../PARITY.md#motion-refinement-in-0942).

The expanded checklist stays at 104/115 (90.4%). These are refinements to
the existing workspace row. Continue step 2 in CELINE-GOAL.md. Outputs are
Sl-Envy-Studio-0.9.42.exe and installer/Sl-Envy-Studio-0.9.42-Setup.exe,
unsigned, with separate FFmpeg and AI runtimes. Studio-0.9.42-motion.mp4
is a close-up of a scripted gesture with the animation sampled in steps.

## Studio 0.9.41 · 2026-12-12

Rei requested thinner framing, quieter Céline suggestions, and the ability to
pull any bottom tab out like water and choose the left or right panel. This
supersedes the old fixed-layout constraint for those interactions. Preserve
the rest of the design. Open suggestions with the sparkle next to the input.
Drag sideways to reorder or lift and drop on a side to open the page there.
The center cancels when both sides are visible. Right-click a tab to choose
a destination or reset the arrangement. Focus a tab and use Alt with an arrow
to place it, Shift with an arrow to reorder it. Use the Céline toggle to
restore the assistant. Placement and order are local preferences.

[Workspace code](../studio/ui/src/lib/PageTabs.svelte) and
[Windows checks](../tests/studio-workspace.mjs) cover both panels, all six
pages, scaling, reduced motion and the closed suggestion menu. See
[PARITY.md](../PARITY.md#workspace-refinement-requested-after-0940) for test
results and timings. The expanded checklist has 104 of 115 done (90.4%),
seven partial and four missing. Step 2 of CELINE-GOAL.md is next.
The 119 help destinations are guidance, not full command coverage.

The local outputs are Sl-Envy-Studio-0.9.41.exe and
installer/Sl-Envy-Studio-0.9.41-Setup.exe. Both are unsigned.
FFmpeg and AI runtimes are separate. Studio-0.9.41-docking.mp4 shows two
scripted drags sampled from the release UI. Its playback rate is illustrative.

## Studio 0.9.40 · 2026-12-12

The user asked for permission-based internet references and reports of
unintended or harmful AI behavior. Both chat windows now have a globe and
a flag on Céline replies. Read [the guide](../CELINE-REFERENCES.md).
Reference lookups are explicit, read-only and excluded from model history.
Do not give the model access to the lookup or reporting commands. Keep
the user approval prompts in place when adding automation or follow-ups.

Public HTTPS articles and Wikipedia work without keys. The optional Brave
provider requires BRAVE_SEARCH_API_KEY. No live key or report inbox was
configured. The report destination is a fixed build-time SL_ENVY_REPORT_HOST.
The default copy-only release never posts to a public tracker. See the
[receiver notes](../tools/celine-inbox/README.md) before configuring it.

Continue step 2 in CELINE-GOAL.md. The expanded checklist has 103 done,
seven partial and four missing. See [checks](../PARITY.md#windows-checks-for-0940).
This release keeps the existing editor design and Exact playback.
Local outputs are Sl-Envy-Studio-0.9.40.exe and installer/Sl-Envy-Studio-0.9.40-Setup.exe. Both are unsigned.
FFmpeg and local AI runtimes are still separate.

## Studio 0.9.39 · 2026-12-12

Classic now delegates to the shared engine planner and workers, with
asynchronous Whisper and beat detection and per-part approval. Both clients
use the same music source selection. A combined promo, captions and ducking
request now edits the interview instead of transcribing the backing track.
No editor layout changes. See [Windows checks](../PARITY.md#windows-checks-for-0939)
for the 278 default tests and additional desktop and real-runtime results.

Local outputs are Sl-Envy-Studio-0.9.39.exe and installer/Sl-Envy-Studio-0.9.39-Setup.exe.
Both are unsigned. Keep FFmpeg and optional model runtimes separate until
the offline pack is ready. The expanded checklist has 102 done, six partial
and four missing. Model access to workers and model-requested Whisper remain
open even though the direct routes work.

## Studio 0.9.38 · 2026-12-12

Ready to become the default Windows editor. All 101 parity rows are done.
This designation leaves Classic installed and file associations unchanged.
The new version rejects stale edit and save replies, stops invalid playback,
avoids redundant save renders and ignores repeated dialog shortcuts.
Native drafts can bypass busy Exact renders. Exact playback reuses one
canvas and keeps the existing monitor dimensions and color scheme.

273 default tests passed. The Windows release passed the three-clip memory
and motion checks, ten reopens, 150 Undo/Redo actions, 144 cached seeks,
all six pages, 119 guidance targets, real model, Whisper and LRCLIB tests.
See PARITY.md for the timing data and limits. New uncached Exact seeks still
take over a second in some runs. Keep profiling them. The unsigned x64 NSIS
setup and portable executable use a static WebView2 loader. Install FFmpeg
separately. Speech and local chat also need their own models.

## Studio 0.9.37 · 2026-12-12

Exact is the only timeline player at the user's request. The fixed Exact
label replaces the old toggle. The audio thread waits for both the first
frame and the mix. Scrubbing still uses native drafts and an Exact frame
when settled. Paused pictures load directly to avoid WebView2 buffering.
Empty projects clear the monitor, stop playback and disable Play. Save
remains Ctrl+S. Undo remains Ctrl+Z. See PARITY.md for the reproduction.

133 engine, 76 Classic, 39 Studio and 24 UI tests passed. Five additional
preview and 16 render tests passed. The x64 NSIS setup matched the portable
binary, launched without a loader DLL, imported video with FFmpeg available
and uninstalled cleanly. Local speech and AI models remain separate.

100 done, one partial and zero missing. Keep preview status. Investigate
memory growth across multiple high-resolution clips and scrub latency while
another frame is being rendered.

## Studio 0.9.36 · 2026-12-12

Céline now highlights all 119 canonical Classic help destinations in a
populated project. Timecode requests move the viewer, including jumps to
zero. Spoken searches rank distinct words, seek to the strongest match
and show clickable alternatives. Editing the project invalidates old jumps.
The existing model safety gate and visual theme are unchanged.

Windows checks covered the help table, pop-out history, all six pages,
transcript navigation, interview edits, mixer and beat requests, and Undo.
Whisper tiny located “blue bird” at 3.74 s on an uncued clip and generated
timed captions and a vertical promo. The recorded music shortcut transcribed
speech over music. Accuracy on sung vocals remains unverified.

132 engine, 76 Classic, 36 Studio and 24 UI tests passed. The default Rust
runs ignored 62 opt-in tests. Svelte reported zero errors and warnings.
The unsigned x64 NSIS setup installed the matching app and uninstalled
cleanly. No adjacent loader DLL is needed. WebView2 setup may need internet.
FFmpeg is required for video import. Local speech and AI runtimes and their
models are separate.

97 done, 4 partial, zero missing. Keep preview status pending Fast audio
limiting, combined color and spatial filters, text effects and longer
multi-source playback tests. See PARITY.md for results and test scope.

## Studio 0.9.35 · 2026-12-12

File now has project rename, Deliver, Quit, recovery management and a
reopenable legacy conversion report. File → Open video and desktop video
drops offer a new project or append. New video projects probe the inputs
before switching and preserve the old edit in recovery. The media pool
filters by type and name and selects individual instances of repeated clips.
The existing transport has a preview volume and scale menu. Back and Next
follow the six workspace tabs. Inspector → Timed speed shares the Classic
range and velocity-ramp logic and interpolation choices.

Fast uses WebGL for neon edges with shared glow and beat settings.
Mixed effect order and text effects still need comparison against Exact.
Rapid project changes previously started unnecessary draft decoding.
The viewer releases old sources on a session switch. The rebuilt candidate
passed one minute of 720p playback without dropped frames and ten reopens
without process memory growth. See PARITY.md for test limits.

Default tests passed for 130 engine, 76 Classic, 36 Studio and 23 UI cases.
The Rust suites left 62 opt-in cases ignored. Svelte reported zero errors
and warnings. Windows checks covered all six pages, the documented keys,
native dialogs, recovery, timing, help highlights, Céline pop-out, AMD AMF,
and real Whisper on speech mixed with music. Test sung vocals separately.
The single-file NSIS installer matched the portable build and uninstalled
cleanly. FFmpeg and optional local AI runtimes and models remain separate.

94 done, 7 partial, zero missing. Studio remains a preview. Continue with
Céline help destinations, editing and interview workflows, Fast audio and
effect fidelity, and longer multi-source stress tests.

## Studio 0.9.34 · 2026-12-12

Drag from empty space on the lyrics lane to select a group. The timeline and
Lyrics panel now share selection, including Ctrl/Shift changes, dragging past
other cues and group deletion. Ctrl+A on Edit selects every line and opens
Lyrics. Ctrl+A there selects visible lines. Timing & looks can align the
active cue with the playhead or stretch the selected timing around the first
start. Keyframe offsets scale with their lines. Select all first to stretch
the full song.

Tools → Track settings stages visibility, mute, lyric lock and both lane
heights. Cancel discards changes. Apply checks for conflicts. Undo restores
the project flags together. Heights are preferences. Céline now targets the
actual timing controls, track menu, Follow, source range and selection.

Default suites passed 204 Classic/engine, 33 Studio and 22 UI tests. Svelte
check reported no warnings or errors. Windows tests covered group crossing,
timing, undo/redo, staged tracks, help highlights, six pages, both timeline
suites, real Whisper, merge, Céline review, clip questions and pop-out. The
recorded-music shortcut transcribed three timed cues using speech over tones.
Sung vocals still need their own validation. The installer matched the
portable build. MP4 import required FFmpeg and passed when it was on PATH.
The test harness now waits for normal app exit before uninstalling.

86 done, 15 partial, zero missing. Studio remains a preview. Continue with
Fast effects and audio parity, the remaining Céline workflows, project
recovery, clip speed tools, other partial rows and long-session checks.

## Studio 0.9.33 · 2026-12-12

Studio and Classic use the same filmstrip sampler. Short clips use one decode
when practical. A portrait FFmpeg fixture took 3.66 s after the change and
13.61 s before it on this PC. Long recordings use sparse seeks. Studio
serializes requests per media type and caps the timeline caches at 48 strips
and 128 waveforms. On very dense timelines some sources may need zooming in
to show their previews. Switching projects discards old results.

Drag the top squares on clips and audio tracks to fade. Trim grips remain
on the outer edges. The final pointer position now determines even a very
quick trim. Overview uses the existing ruler space to preserve the layout.
Drag to seek when fitted, or pan the visible window after zooming. Follow
can be disabled. A second live viewer was skipped to keep the layout intact.

Default suites passed 203 Classic/engine, 31 Studio and 20 frontend tests.
The FFmpeg portrait test also passed separately. Svelte check was clean.
The Windows media, timeline and six-page tests passed, as did the temporary
NSIS install, binary comparison and uninstall. Setup still requires FFmpeg
for normal editing. Installed import now names the editor folder correctly
if it is unavailable. The same MP4 imported with FFmpeg on PATH.

Parity is 82 done, 19 partial and zero missing. Continue with lyric selection
across the timeline and Lyrics panel, staged track settings, playback effects
and the remaining checks in PARITY.md. Studio remains a preview.

## Studio 0.9.32 · 2026-12-12

The timeline menu and blade target the clicked layer. Use Ctrl+C and Ctrl+V
to copy video within a project and paste at the playhead. Ctrl+D duplicates
video, audio or bars. The clip menu changes tracks and detaches audio.
The Inspector now edits source in/out, timeline position, pinning and track.
Double-click a video gap to close it. Shift includes later audio, unlocked
lyrics, images and slow ranges. Close gaps moves only video by default.

Windows tested these gestures and history with tests/studio-timeline.mjs.
The six-page smoke test passed. Default suites passed 199 Classic/engine,
30 Studio and 15 frontend tests, with 61 Rust cases ignored. Svelte check
reported zero warnings or errors.

Distribute Sl-Envy-Studio-0.9.32-Setup.exe for Windows x64. This unsigned
per-user installer can download WebView2 if needed. The installed app matched
the portable executable and needed no WebView2Loader.dll. The test install
opened with FFmpeg unavailable and reported a missing dependency on video
import. It imported the same MP4 when FFmpeg was on PATH. Uninstall passed.
A clean Windows system without WebView2 remains untested. For media import,
Exact preview and export, provide ffmpeg.exe on PATH or beside the installed
sl-envy-studio.exe. The import error still uses the Classic filename.
Whisper and Céline models remain separate.

The parity audit has 80 done, 21 partial and zero missing. Keep Studio in
preview. Remaining work includes timeline fades, playback effects, editing
workflows, shortcuts and long-session validation.

## Studio 0.9.31 · 2026-12-12

Deliver's existing hardware toggle now probes H.264 encoders in the order
NVIDIA NVENC, AMD AMF, Intel Quick Sync, then CPU. Each GPU must encode a
frame with the export settings before it is selected. Export failure tries
the next candidate. Disabling hardware forces libx264. The queue reports
the encoder, including changes during a retry. The MP4 and AAC format stays
the same. The Windows RX 7800 XT test verified AMF and CPU outputs at 720p
48 fps through Deliver and decoded both files. Retest NVENC and Quick Sync
on matching hardware.

The exact Céline shortcut “Write the lyrics from my music” was being treated
as songwriting. It now uses local Whisper in line mode. Selecting an audio
track targets that track. Otherwise Céline uses the main song or a sole
audio track and asks for a selection if several tracks have no main song.
The draft shows up to five timed cues and warns before replacing lyrics.
Missing audio produces no original draft. Explicit songwriting is still
available. The model safety gate remains in place.

Windows tested the shortcut with known speech over tones, a selected track,
Keep/Undo and a missing source. Accuracy for sung vocals still needs testing.
The six-page smoke test and Céline help, review, clip and pop-out checks
passed. The NSIS test verified the installed binary and static WebView2
loader and uninstalled it. The default suites passed 193 Classic/engine,
30 Studio and 15 frontend tests. Of 61 ignored Rust cases the hardware
export integration test also ran separately and passed.

The parity goal remains active at 76 done, 25 partial and zero missing.
Continue with the timeline actions in src/timeline_edit.rs, then the
remaining playback, workflow and long-session checks in PARITY.md.

## Studio 0.9.30 · 2026-12-12

Audio detects beats from the selected track and maps them through its trim,
start and speed for the grid, drag snapping and split. Bulk beat cuts and
render effects keep Classic's default music source. Generate lyrics in the
track controls starts Whisper for that track, then opens Lyrics for review.
Windows QA detected 14 percussion beats and transcribed a separate speech
track with the local model. Apply and Undo passed.

Ctrl+K → Fullscreen viewer isolates the preview and transport. F11 toggles
the whole editor. Escape exits fullscreen before clearing lyric selection.
See tests/studio-window.mjs for the Windows checks.

Fast playback now applies pixelation, RGB split and temporal grain on the
decoded video with WebGL2. Grain accounts for monitor size and uses its own
noise sequence. Exact takes over on context loss, for unsupported filter
orders, neon edges and advanced captions. PARITY.md records the measured
differences including high-contrast boundaries that still need work.

192 Classic/engine, 30 Studio and 15 frontend tests passed. 61 Rust tests
were ignored. Svelte reported no errors or warnings. Windows checks covered
all six pages, keyboard and focus behavior, Save As, render queue and CPU
fallback. NVIDIA worked in the earlier development run. In the final run,
FFmpeg reported no CUDA device and both 48 fps exports used CPU. Recheck
NVENC when available. The NSIS installation matched the portable executable,
needed no adjacent loader DLL and uninstalled successfully.

Preview remains active with 76 of 101 audit rows done and 25 partial.
Next work includes neon edges, text effects, clip and timeline controls,
Céline workflow comparisons, remaining shortcuts and long-session testing.

## Studio 0.9.29 · 2026-12-12

Fast playback applies temperature, tint, luma gamma, posterize and duotone
to the WebView's decoded video. The effect values come from the same engine
functions used by Exact. Windows SDR color patches averaged 1.7 to 4.0 of
255 channel levels from Exact across the verified grades. A 720p moving clip
with Fast grading reported 53 decoded frames and zero drops over 2.17 seconds.

Posterization after another grade uses Exact because intermediate color
rounding can change a discrete color band. Pixelate, neon edges, grain,
RGB split, text effects and some effect combinations also use Exact.
191 Classic/engine tests, 27 Studio tests and 12 frontend tests passed.
The Windows build passed the six-page editor smoke test and the installer
passed a temporary install and uninstall.
The full Fast parity and regression rows remain open.

## Studio 0.9.28 · 2026-12-12

Classic and Studio share the Windows Media Foundation decoder. In Studio,
eligible scrub frames use a reusable source reader and a separate draft cache.
The shared FFmpeg graph still provides settled pictures and frames with active
compositing or effects. Formats that Media Foundation cannot open use the same
fallback. Studio shows the decoder and timing in the existing viewer status.

On a 720p H.264 test clip, the first native draft took 612 ms. Warm drafts
took 14 ms versus 1,060 ms through Exact at the same preview size. The Windows
test compared the pixels, verified portrait letterboxing and caption fallback,
and dragged and released the playhead to check the transition back to Exact.
The Windows installer passed install and uninstall. 191 Classic/engine tests,
26 Studio tests, nine frontend tests and both native decoder checks passed.
Studio remains a preview while the Fast effect and regression rows are open.

## Studio 0.9.27 · 2026-12-12

Look → Overlays & key → Chroma key & matte can analyze characters or
first-person hands and weapons in a gameplay clip. Classic and Studio share
the same local segmentation worker, with live progress, a full-rate option,
and cancellation. Studio finds the `foreground-ai` folder beside the editor
or in the extracted Sl-Envy Offline installation. Saved masks live in
`Sl-Envy Masks` beside the source clips. A completed mask is an undoable edit.

The Windows app generated and rendered both modes on gameplay recordings.
It verified progress, cancel cleanup, matte view, mask removal and undo,
saving, reopening, and applying a completed mask during playback. The
reopen test used a fresh app profile and rendered both saved masks. The
x64 NSIS setup installed the identical MSVC binary and passed uninstall.
190 Classic/engine tests, 24 Studio tests and nine frontend tests passed,
along with the Classic integration test that renders a reopened gameplay mask.

Windows shortcut testing also covered `S`, Ctrl+B, Ctrl+Z, Ctrl+Shift+Z,
Ctrl+S, F11, `A`, `B` and `N`. A preview test completed 144 cached revisits
and retained about 81 KiB of WebView JavaScript heap after collection.
`PARITY.md` has 71 done and 30 partial rows. Native Fast effects, native
decoding and the full regression pass remain open. Studio remains a preview.

## Studio 0.9.26 · 2026-12-12

The program monitor can open a caption in the Inspector, show its context
actions, and drag its position with Classic's look inheritance and center
snapping. A drag is one undo step. Reset restores alignment for the project.
The monitor timecode accepts typed seeks. `+`, `-` and `0` zoom and fit the
timeline, and Ctrl+K includes Fit timeline. Alt+P from Media opens the viewer.
The Medal library filters by Classic's five length buckets and adds duration
badges backed by a cache keyed to file size and modification time.

Windows testing opened all six pages with video, audio, captions and an image.
It exercised caption text editing, drag, undo, redo and reset, frame/arrow
seeking, typed timecode, zoom/fit, action search, viewer focus and Medal
duration filters. A viewer screenshot using the same fixture matched the
0.9.25 panel positions and styling. The x64 setup passed a temporary install
and uninstall with the identical app binary and the static WebView2 loader.
Rust passed 189 Classic/engine tests and 23 Studio tests. Nine frontend tests
passed and Svelte emitted no diagnostics.

`PARITY.md` tracks the remaining gameplay mask workflow, native playback
effects, and regression coverage. This release remains a preview.

## Studio 0.9.25 · 2026-12-12

Fast keeps WebView playback for projects it can display faithfully. Projects
using advanced picture effects, caption effects, or a keyed foreground fall
back to the shared Exact renderer, with the reason shown in the transport.
Exact scrubbing renders a half-resolution, frame-aligned draft and requests a
full-resolution frame after release. A 64-frame, 24 MiB cache reuses requested
frames until the project is edited. Native Fast effect rendering and a native
decoder remain in `PARITY.md`.

The MSVC portable app uses the static WebView2 loader. To bundle the release
as a single NSIS setup file, run this from the `studio` directory after the
UI and MSVC release builds. The command uses Tauri CLI 2.13.0.

```powershell
tauri bundle --bundles nsis --config tauri.nsis.conf.json --no-sign --no-binary-patching --ci
```

The setup installs per user. It uses Microsoft's WebView2 bootstrapper on
systems that still need the runtime. FFmpeg and FFprobe use the existing
installation or PATH. The temporary Windows installation and uninstall test
confirmed that setup included the same versioned build and installed no loader
DLL. The Windows app check confirmed Exact playback when Fast is selected for
a gamma project and a cache hit on a repeat seek. Studio passed 22 Rust tests
and five frontend tests. The release is still a preview.

## Studio 0.9.24 · 2026-12-12

Classic and Studio now use the same Céline feature catalog. Studio opens
and highlights available controls, answers clip questions from the project,
and shows individual Review checks with preview links. The chat, composer
and active turn stay together when moving between the main and separate
windows. Draft IDs are tied to the project session and revision.

The integrated suites passed 188 Classic/engine tests, 19 Studio tests
and five UI tests. The 0.9.23 desktop app also ran the installed local
Céline model and returned a reply and a draft. Windows 0.9.24 verified the
render queue highlight, a numbered clip question, Review checks, and
restoring the composer and conversation after closing the pop-out.

## Studio 0.9.23 · 2026-12-12

Preferences now exposes the shared Classic interface, motion, start page,
media pool, playback, timeline, Whisper, autosave and hardware export
settings. The startup orb is a Studio preference. Restore defaults preserves
settings outside this dialog, including the model provider.

Lite reduces Exact render sizes while Fast continues to decode source video
in WebView. Changing Lite updates the next still or Exact playback start.
Preview mute silences Fast and Exact without resetting their clocks. Larger
lane heights can be scrolled. Native project loading now accepts UTF-8 files
that start with a byte-order mark.

The workspace suite passed 183 Classic/engine tests and the Studio suite
passed 18 tests. Svelte emitted no diagnostics. Windows desktop checks
confirmed startup page, start-muted, interface scaling at 125%, accent,
reduced motion, arrow-key step and restoring defaults.

## Studio 0.9.22 · 2026-12-12

The Lyrics page adds Whisper transcription with a review before replacement,
the timeline mix, the main song and individual track sources. Apply,
merge, delete, shift, review and look assignment use the shared undo history.
Text and cue bounds can be edited in the page. Selection supports Ctrl, Shift,
Ctrl+A and Delete. Classic's timeline marquee and stretch/retime controls
remain in the parity audit.

Real local Whisper and FFmpeg transcribed a generated test sentence from all
three source types, including a trimmed track with a nonzero timeline offset.
The Windows Lyrics smoke test covered merging lines, real Main song Whisper
review, applying the transcript and undoing it. A live LRCLIB query returned
matching results from the Studio command.

## Studio 0.9.21 · 2026-12-12

Look retains its existing panel and Quick looks, which now apply in one
undo step. Text adds the shared Classic caption presets and scopes, reusable
looks, per-line style, effects and animation. Picture exposes grading,
stylize, Neon Edges, motion blur, adjustments and impacts. Overlays & key
adds image keyframes, cinematic-bar ranges, chroma sampling and a matte
editor. Batch caption look mixing, viewer caption dragging and gameplay AI
mask generation remain in the parity audit.

The integrated source passed 180 Classic/engine tests, including the Classic
preset tests that moved into the engine, nine Studio tests and 16 FFmpeg
render tests. The Windows Look check exercised saved-look creation and undo,
Neon Edges, adding cinematic bars and source-frame sampling.

## Studio 0.9.20 · 2026-12-12

Deliver now runs a serial render queue with per-job project snapshots,
progress, cancellation, removal, recent history and retry. Queued exports
continue across page and project changes. Export jobs use the shared NVIDIA
encoder with CPU fallback when enabled.

Deliver includes the Classic project name, size presets, frame rate,
quality, original bitrate multipliers and SRT export. The hardware toggle is
saved in Studio and will move into the shared preferences during that phase.

The lockfile tests passed in the Deliver checkout (88 engine, 80 Classic,
nine Studio and three Fast audio tests). A shared-export integration test
produced 48 fps H.264/AAC on the Windows PC with both NVIDIA encoding
(1280×720) and CPU fallback (128×128). Submitting the native Save dialog
in the desktop automation remains unverified. Look is the next parity step.

## Studio 0.9.19 · 2026-12-12

Branch `studio-0.9` is based on remote `f32a5a1` (0.9.16) and includes the
PC's `5941da9` (0.9.17) and `51ed562` (0.9.18) commits. Classic 0.9.9 is the
reference application. The previous handoff was available in Downloads and
described Studio 0.9.3. `PARITY.md` records the current source audit.

### Changes

- The Audio page has a track selector, audio-only import, track gain and
  fades, a main song file picker, caption-driven music ducking and beat
  detection. Edits use the project undo history.
- Ending the export at the last audio or video item keeps the editable
  timeline and marks the earlier export end.
- Fast preview follows track ranges, fades, mute, gain and ducking.
  It uses WebView audio and leaves limiting to the Exact/export path.
- Exact can start an audio-only project. Playback events carry a run ID so
  finishing an earlier request cannot stop a newer run or move its playhead.

### Build and verification

Run these commands from the repository root with Node 22 and the Windows
MSVC Rust toolchain.

```powershell
npm.cmd --prefix studio/ui ci
npm.cmd --prefix studio/ui run check
npm.cmd --prefix studio/ui test
npm.cmd --prefix studio/ui run build
cargo test --workspace --locked
cargo test --manifest-path studio/Cargo.toml --locked
cargo build --manifest-path studio/Cargo.toml --release --locked
```

The build embeds `studio/ui/dist`. Keep Vite's CSS minification off to preserve
the glass backdrop rendering. The MSVC build uses the static WebView2 loader
and needs the WebView2 Runtime on Windows. GNU builds still need their loader
DLL. FFmpeg and FFprobe can be beside Studio or on PATH. Whisper and Céline
can use the `speech` and `assistant` folders from the Classic installation.

The 0.9.18 baseline passed 165 locked Rust tests and 16 FFmpeg render smoke
tests. The 0.9.19 Audio source passed 167 locked Classic/engine tests, five
Studio Rust tests, three Fast audio tests and the targeted audio-only FFmpeg
preview test. The 0.9.19 MSVC release launched in an isolated folder without
`WebView2Loader.dll`. The Windows desktop smoke tests covered mixer changes
and undo, non-silent Fast audio through Web Audio, Exact playback and pause,
an audio-only timeline and a video timeline, and beat detection on a
generated music fixture.

### Remaining work

Render queue and hardware encoding on Deliver are next. Then follow the
remaining items in `PARITY.md` in the requested order. Classic's selected
audio-track beat source and transcription entry point remain outstanding.
Real LRCLIB lookup, Whisper and Céline verification are pending. Studio
remains a preview until the parity and Windows verification pass.
