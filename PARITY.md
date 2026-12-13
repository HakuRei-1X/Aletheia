# Aletheia parity

Reference: Classic 0.9.9. Audit baseline: Studio 0.9.18 (`51ed562`), which includes
the two PC commits after remote `studio-0.9` (`f32a5a1`). The local 2026-12-09
handoff describes 0.9.3, so the audit also uses the current source and
[`tests/VALIDATION.md`](tests/VALIDATION.md). Studio was renamed Aletheia in 0.9.49. Historical version names are retained.

**Done** means the equivalent action is wired through Studio's UI and backend.
**Partial** means some behavior, controls, shortcuts, or required verification
are outstanding. **Missing** means Studio has no corresponding workflow.
These are source-level findings. Windows runtime results are tracked below.
The 0.9.38 release passed the original Classic parity checks. The [expanded Céline goal](CELINE-GOAL.md) is active. Default promotion is pending the additional checks below.

## Shell and project files

Classic inventory: [menu bar and project actions](src/main.rs),
[action search and shortcut help](src/palette.rs),
[draft recovery](src/recovery.rs).
Studio: [shell](studio/ui/src/App.svelte), [File menu](studio/ui/src/lib/FileMenu.svelte),
[action search](studio/ui/src/lib/Palette.svelte), [project commands](studio/src/main.rs).

| Classic feature | Studio | Evidence or remaining work |
| --- | --- | --- |
| File menu and window controls | Done | File includes project rename, Deliver and Quit. Title-bar drag and window controls remain available. Rename uses project undo. |
| New, open native JSON, save, save as, dirty status | Done | File menu, toolbar and project commands. |
| Open or drop legacy `.lyricsproj` and show conversion report | Done | Open, drop or launch an archive. File → View import report shows conversion warnings, counts and extracted media for the current import. |
| Reopen autosaves, rename them and remove them | Done | File → Autosaves shares recovery labels with Classic, supports search and sorting, and protects active drafts from deletion. |
| Edit menu actions | Done | Toolbar, Tools and action search cover undo, redo, split, preferences and selecting every lyric. Ctrl+A on Edit opens Lyrics with all cues selected. Ctrl+A on Lyrics selects the filtered set. |
| View menu actions | Done | Inspector, viewer focus and fullscreen are accessible. Preferences exposes media pool visibility, Lite and motion controls. |
| Playback menu actions | Done | Transport, shortcuts and search offer playback and navigation. |
| Workspace tabs and guided Back/Next navigation | Done | Back and Next step through the same six tabs. Endpoints and narrow navigation passed on the Windows WebView. |
| Help menu, keyboard reference and version | Done | Version badge, `?` shortcut reference, and action-search entry. |
| Ctrl+K action search, keyboard results and selection | Done | Includes Fit timeline and the shortcut reference. The Windows smoke test opened search, filtered to Fit and ran it with Enter. |
| Startup and app/preview fullscreen | Done | Startup orb and F11 are wired. Ctrl+K → Fullscreen viewer isolates the monitor and transport, then restores focus on exit. |

## Media, viewer and timeline

Classic inventory: [editor](src/main.rs), [Medal library](src/library.rs),
[monitor](src/program_monitor.rs), [timeline commands](src/timeline_edit.rs),
[viewport](src/viewport.rs), [track dialog](src/track_dialog.rs).
Studio: [Library](studio/ui/src/lib/Library.svelte), [Viewer](studio/ui/src/lib/Viewer.svelte),
[Timeline](studio/ui/src/lib/Timeline.svelte), [Tools](studio/ui/src/lib/ToolsMenu.svelte),
[`Session`](engine/src/session.rs) and [Inspector data](engine/src/inspect.rs).

| Classic feature | Studio | Evidence or remaining work |
| --- | --- | --- |
| Import video, audio and images via picker and drop | Done | Import picker, app and timeline drops, shared media importer. |
| Media pool filters, selection, drag to timeline and replace-or-add prompt | Done | Filter by name and media type. Each clip is individually selectable, including repeated files. File → Open video and external video drops offer a new project or append. Direct timeline drag adds a copy. |
| Medal detection, folder choice, bookmarks, filename/game filter, preview, multi-import | Done | Library page and commands. |
| Medal duration filters and cached duration badges | Done | Studio uses Classic's duration buckets and caches probed lengths by path and file fingerprint. Windows verified filtering and badges with 5 s and 35 s clips. |
| Play/pause, frame stepping, scrub, start/end and one-second jump | Done | Viewer and shell transport. |
| Type a timecode, set preview volume/mute and preview scale | Done | Timecode, mute, live preview volume and 40–100% monitor scale work independently of the project mix. |
| Click a caption, context-edit it, drag/reset caption placement | Done | Windows verified click-to-edit, right-click editing, dragging, reset and undo/redo. Placement uses Classic's inherited look scope. |
| Timeline seek, clip/item move, trim edges and blade | Done | Timeline pointer handlers and shared edit and drag commands. |
| Clip cut, join, duplicate, copy/paste, delete, layer raise/lower | Done | The timeline menu targets the clicked layer. Ctrl+C copies the selected clip, Ctrl+V pastes at the playhead and Ctrl+D duplicates clips, audio tracks and bars. The clipboard is scoped to the project. |
| Clip/source properties: speed, source range, timeline position, audio mute | Done | The Inspector edits speed, source in/out, pinning, timeline start, track and mute. Source trims respect known media bounds and clamp fades. |
| Duration/speed ramps, velocity ramp, local slow motion and frame blending | Done | Inspector → Timed speed adds and edits local ranges and velocity ramps. Repeat frames, frame blend and optical flow share Classic settings. |
| Gap hover/seek, double-click and close gaps | Done | Double-click a hatched gap to close it. Shift also moves later audio, unlocked lyrics, images and slow ranges. Close gaps moves video only. |
| Waveform, video filmstrip and visual fade handles | Done | Classic and Studio share a 12-frame sampler. The Windows test checked a silent trimmed clip at 2×, both video fade handles, an audio fade and undo/redo. |
| Ruler, overview, zoom/fit and follow | Done | Toggle Overview in the ruler corner to seek at fit or pan when zoomed. Follow can be switched off. The existing monitor stays visible instead of adding another viewer. |
| Snap edges/playhead, bypass, beats | Done | Timeline snap, Alt bypass, beat markers and snap-to-beat. |
| Detect beats, cut on 1/2/4 beats and snap existing cuts | Done | Tools and shared project edits. Windows worker smoke test is outstanding. |
| Show tracks, mute video/audio, lock lyrics, mix game audio | Done | Tools checkboxes and shared project flags. |
| Track settings and adjustable lane heights | Done | Tools → Track settings stages visibility, mute, lyric locking and both lane heights. Apply checks for stale settings. Project flags undo together. Heights remain preferences. |
| Text, audio, image and timed effects as selectable timeline items | Done | The 0.9.18 view adds derived items for more effects. Editing capabilities are tracked separately below. |

## Audio

Classic inventory: [Audio inspector and timeline](src/main.rs),
[audio context actions](src/timeline_edit.rs). Studio: [Inspector data](engine/src/inspect.rs),
[project model](engine/src/model.rs), [UI shell](studio/ui/src/App.svelte).

| Classic feature | Studio | Evidence or remaining work |
| --- | --- | --- |
| Audio page and mixer track selector | Done | The Studio Audio page lists the main song and each track, including tracks outside the current output range. |
| Track add, trim, gain, mute, fades and delete | Done | Audio's mixer and the timeline share the Inspector's controls and the same edit history. |
| Add/replace, remove and adjust main song gain | Done | The Audio page can pick and probe a main song, set gain and undo replacement or removal. |
| Mute video sound or detach to an audio track | Done | The clip menu detaches active audio to a track, preserving trim, speed, start time and fades. Undo restores the original sound. |
| Music ducking enable, level, ramp and caption-derived ranges | Done | Audio applies the shared ducking model. Exact uses the export mix, including both ramps. |
| Mix gameplay under music and stop at the last audio/video item | Done | The mixer exposes both switches. Export end is marked independently from the editable tail. |
| Detect beats from music on the Audio page | Done | Audio and Tools use the selected track or default music. Windows detected 14 beats on a separate percussion track. Tests cover trim, speed and split snapping. |
| Generate lyrics from the selected audio track | Done | Generate lyrics on Audio starts Whisper for that track and opens Lyrics for review. Windows verified speech recognition, apply and undo with a different main song. |

## Lyrics and look

Classic inventory: [lyrics](src/lyric_panel.rs), [Whisper](src/transcribe.rs),
[caption canvas](src/caption_canvas.rs), [style and animation](src/style_panel.rs),
[built-in presets](src/workspace_ui/presets.rs), [chroma key](src/chroma_editor.rs),
[gameplay masks](src/gameplay_ai.rs), [overlay and look controls](src/main.rs).
Studio: [Lyrics](studio/ui/src/lib/Lyrics.svelte), [Look](studio/ui/src/lib/Look.svelte),
[Inspector data](engine/src/inspect.rs), [caption worker](studio/src/speech.rs).

| Classic feature | Studio | Evidence or remaining work |
| --- | --- | --- |
| SRT import and save, cue lock | Done | File and Tools menus use the shared engine. |
| Whisper source, model, language, mode, lead-in, alignment, cancel and apply | Done | Lyrics offers Timeline mix, Main song and individual tracks, with shared Whisper settings, preview and undoable apply. |
| Add/edit/delete captions and edit in/out | Done | Lyrics page and the shared Inspector edit text and timing. |
| Multi-select, marquee, select all, merge and batch delete | Done | Drag in empty lyric lane space to select a region. The panel and timeline share Ctrl/Shift selection. Dragging a group moves all selected cues. Selection follows the same words after cues cross. |
| Confidence/review filters, line audition and mark reviewed | Done | Lyrics exposes review and confidence filters, audition and per-line or selected review state. |
| Correct lyric timing, shift selected/all, stretch and retime | Done | Timing & looks shifts selected/all, aligns the active start to the playhead and stretches selected cues, spacing and animation keys around the earliest start. The line editor adjusts individual boundaries. |
| Published-lyrics lookup, alignment, review and one-undo corrections | Done | Studio adds LRCLIB lookup and per-correction selection. The Windows command returned a matching result from the live service. |
| Text font/weight/case, fill, spacing, line layout and positioning | Done | Text panel exposes caption typography, fill, layout and position fields. |
| Outline, shadow, neon glow, panel/background, shading and foreground depth | Done | Text sections edit the shared style and foreground settings. |
| Built-in caption presets, scopes, saved/imported looks, assign/mix looks | Done | Look shares Classic's preset catalog and scopes. Lyrics can assign and cycle looks across selected lines. |
| Per-line style and overrides, timed lyric styles | Done | The Text panel edits the selected line's look and overrides, and can reset them. |
| Caption animation, lyric keyframes and canvas placement | Done | Text panel has motion settings and keyframes. Viewer hit targets follow motion and support placement for captions without moving animation or keyframes, as in Classic. |
| Stackable text effects and presets | Done | Text panel authors effects stored by the shared renderer. Exact preview uses that renderer during playback. |
| Picture grade, transforms, film effects and grade presets | Done | Picture panel exposes Classic controls and named grade looks. |
| Stylize, neon edges, impact presets, timed adjustments and motion blur | Done | Picture panel authors effects on the shared timeline and supports adding impacts on the beat. |
| Chroma key, color sampler, matte modes, mask trace and mask animation | Done | Overlays & key can sample source frames, show the matte, trace a mask and edit its bounds. Desktop verification is pending. |
| Gameplay subject and weapon/hand mask generation, progress and cancel | Done | Studio uses Classic's local segmentation worker. Windows verified both modes, live progress, cancellation, matte view, removal and undo, and render after saving and reopening the project. |
| Image overlays: position, size, opacity, timing, fade and animation | Done | The overlay editor exposes fields, presets and keyframes. |
| Cinematic bars: create, adjust ranges and enter/exit animation | Done | Overlays & key can create, edit and remove bar ranges, including height and transitions. |

## Deliver

Classic inventory: [queue and export inspector](src/main.rs),
[encoding settings](src/encoding.rs). Studio: [Deliver UI](studio/ui/src/lib/Deliver.svelte),
[command and worker](studio/src/deliver.rs).

| Classic feature | Studio | Evidence or remaining work |
| --- | --- | --- |
| MP4 export, progress, cancellation, failure and reveal | Done | Deliver uses the shared engine and app-level queue. |
| Render queue, remove pending jobs, history and retry | Done | The queue renders project snapshots in order, exposes recent jobs across page changes and retries the original settings. |
| Hardware encoding with CPU fallback | Done | Studio 0.9.31 probes NVIDIA NVENC, AMD AMF and Intel Quick Sync and shows the active encoder. Windows export on an RX 7800 XT produced h264_amf and switching off GPU encoding produced libx264. NVENC passed in an earlier build. Intel needs a hardware run. |
| Original, social targets and quality | Done | Original, TikTok, Reels, Stories and Phone with the engine settings. |
| Output size/aspect presets, FPS edit and export name | Done | Deliver edits the project name, frame rate and Classic's five size presets with undo. |
| Encoding multiplier and export settings | Done | Original exports expose Classic's bitrate multipliers. Social targets use the same engine caps. |
| Save SRT directly from Deliver | Done | Deliver and File call the same SRT export action. |

## Preferences

Classic inventory: [all preference sections](src/prefs.rs) and
[application](src/main.rs). Studio: [dialog](studio/ui/src/lib/Preferences.svelte),
[speech preferences](studio/src/speech.rs) and [AI settings](studio/ui/src/lib/CelineSettings.svelte).

| Classic option | Studio | Evidence or remaining work |
| --- | --- | --- |
| Interface scale and accent | Done | Shared Classic settings apply to Studio and Céline's separate window. The default retains the Studio palette. |
| Start page and Edit media pool visibility | Done | Studio uses the shared workflow index and preserves the media pool preference. |
| Ambient and reduced interface motion | Done | Ambient scenes and motion respond to the shared choices. |
| Preview quality and start muted | Done | Lite renders reduced-resolution frames. Preview can start muted and toggle sound during playback. |
| Arrow-key step and video/audio lane heights | Done | Studio applies the shared seek step and maps classic lane settings to the existing Studio default heights. |
| Default Whisper model, language, mode, lead-in and alignment | Done | Preferences share relevant JSON fields with Classic. |
| Autosave interval | Done | Studio loads and stores the interval and uses it in the session. |
| Hardware export and restore defaults | Done | Deliver uses the shared hardware setting. Restore defaults resets the settings this dialog owns. |
| Built-in / GGUF / own server, model paths / endpoint / key | Done | Céline settings provide the three backend choices. The local model ran on Windows in 0.9.23. |

## Céline

Classic inventory: [FEATURES, planner and workers](src/celine.rs).
Studio: [chat](studio/ui/src/lib/Celine.svelte), [pop-out](studio/ui/src/CelineWindow.svelte),
[turn handler](studio/src/celine.rs), [shared workers](engine/src/swarm.rs)
and [safety gate](engine/src/safety.rs).

| Classic ability | Studio | Evidence or remaining work |
| --- | --- | --- |
| Feature discovery covering Classic's `FEATURES` entries | Done | Classic and Studio use the shared feature registry and aliases. |
| Show me where, open exact sections and highlight controls | Done | All 119 Classic names led to the expected visible target in Windows on a populated project. Chat-only actions highlight the composer. |
| Project facts and clip-targeted questions | Done | Deterministic answers cover numbered, named, selected and current clips. |
| Editing actions, beat cuts, dialogue/music Whisper, looks, volume and ducking | Done | Compared the Classic planner and shared workers. Windows checks included volume, ducking, beat cuts, speed, black and white, and Whisper for dialogue and music. |
| Interview promo, select quotes, find speech, remove filler/ranges, reframe and captions | Done | Verified ranked search and seek, quote selection, filler and range cuts, 9:16 reframe, timed captions, review and Undo on clips with and without an existing transcript. |
| Activity history, step outcomes, target jumps and Review per-check findings | Done | Studio shows structured Review checks and can preview a draft at a check target. |
| Draft preview, Keep and Undo | Done | Shared project history and app events support the draft flow. |
| Chat history, including pop-out and return | Done | One conversation owns the running turn, composer and draft IDs. The pop-out mirrors it. |
| Safety gate on model requests and responses, transcript/lyrics treated as data | Done | Studio uses the shared `engine::safety` path. Recheck every model entry when extending the planner. |
| Open-ended chat against a real model | Done | The 0.9.23 Windows command ran the bundled local model and returned a reply with one draft. |

## Shortcuts

Classic source: [shell key handler](src/main.rs), [shortcut reference](src/palette.rs)
and [timeline zoom](src/viewport.rs). Studio source: [key handler](studio/ui/src/App.svelte).

| Keys and behavior | Studio | Evidence or remaining work |
| --- | --- | --- |
| Ctrl+S, Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y, Ctrl+K, Ctrl+, | Done | Save, history, search and preferences handlers. |
| Space and J/K/L | Done | Shuttle keys and Classic's ten configured seek steps are wired. |
| Comma/period and Home/End | Done | Frame step and timeline bounds. |
| Left/Right and Shift+Left/Right | Done | Unmodified arrows use the shared seek step. Shift uses one second. |
| S | Done | Split at playhead. |
| Alt+P, F11, Esc | Done | Windows verified focus from Media, F11 and Esc, viewer fullscreen restoring focus and Esc exiting fullscreen before clearing lyric selection. See tests/studio-window.mjs. |
| Ctrl+A and Delete in Lyrics | Done | Select visible cues and delete selected cues, including keyboard routes. Ctrl+A on Edit selects all cues. |
| +, -, 0 and ? | Done | Windows verified zoom in/out, fit and the shortcut reference. |
| Alt+F4 | Done | Windows window close. |
| Studio additions | Done | Ctrl+N/O/I/Shift+S, Ctrl+B, A/B/N/I, Delete/Backspace. Test alongside the Classic bindings and while typing. |

## Playback, release and verification

| Requirement | Studio | Evidence or remaining work |
| --- | --- | --- |
| Exact playback, audio-only projects and mixer routing | Done | Composited playback uses the shared renderer and audio mix. Studio can play a compatible clean source directly or prepare the current edit as a continuous movie. |
| Temperature, tint and combined spatial and color effects in playback | Done | Playback uses the shared FFmpeg filters. The regression compares live and export graph order at matching resolution and rate. |
| Gamma, posterize, duotone, pixelate, neon edges, grain, RGB split and text effects in playback | Done | Windows played a project stacking these effects with karaoke captions. The former Fast renderer and its approximations are no longer used for playback. |
| Smooth scrubbing and native decoding | Done | Studio shares Classic's Media Foundation source decoder for eligible Windows scrub drafts. Composited frames and settled previews use the shared render graph. Windows tested pointer scrubbing, portrait letterboxing and independent caches. Warm draft latency was 14 ms versus 1,060 ms for the same stills through Exact on the 720p test clip. |
| One-file Windows release and install | Done | The x64 MSVC app launches without a loader DLL. The single-file Tauri NSIS installer passed a temporary per-user install and uninstall on Windows. |
| Every page and shortcut on Windows | Done | All six pages and the listed key bindings were exercised in Windows WebView2. See 0.9.35 checks below for methods and scope. |
| Undo/redo, timing, stutter and memory | Done | The release passed the empty-project and mixed-history checks, 144 cached seeks, three-source playback and ten project reopens. Measurements are below. |
| LRCLIB, Whisper and Céline with real data | Done | Live LRCLIB, local Whisper and the installed Céline model were exercised in Studio on Windows. |

## Active goal extension for Céline · 2026-12-12

The current Studio goal includes the work below. Preserve the original
Classic parity requirements and the later decision to use Exact playback
only. The 101 Classic rows describe 0.9.38. The expanded goal remains open
until the rows below are done and the checks in [CELINE-GOAL.md](CELINE-GOAL.md)
pass. Run the implementation from that file in order.

| Additional requirement | Studio | What remains |
| --- | --- | --- |
| Shared Classic and Studio planner | Done | Both clients use swarm::understand and swarm::execute. Checked interview promos, dialogue ducking and recorded music on both sources. |
| Model access to the editor workers | Done | The worker schema covers all 34 steps. Verified progress, review, a combined draft, Keep and Undo on Windows. |
| Model-requested transcription | Done | Classic and Studio ran real Whisper jobs through the shared model path. Verified recorded words, options and draft isolation. Studio also tested Keep, Undo, missing selection and cancellation. |
| Flexible editing language | Done | Studio routes unfamiliar requests to the guarded model, clarifies unclear targets and preserves direct shortcuts. See 0.9.48 tests and limits below. |
| Project and selection context | Done | Bounded snapshots prioritize the selected item across all seven kinds. Includes recent draft summaries, effects, levels, ducking, beats and format as space allows. See 0.9.51 and CELINE-GOAL.md. |
| Stop an active Céline turn | Done | Both windows share one turn ID. Stop ends local inference, disconnects the HTTP client or cancels the turn’s private Whisper job. |
| Drafts across unrelated edits | Done | Merges compatible sections at Preview and Keep. Rejects conflicts during or after inference. See 0.9.52. |
| Draft-aware follow-ups | Done | Tested both windows, numbered revisions, independent step reversal, captions, looks, track levels, clip speed and mute. Linked steps require a whole-draft reversal or new edit. |
| Every user-facing Studio command and feature | Partial | [Action search, selection, File, Deliver and Inspector fields](COMMANDS.md) mapped. Recovery, page controls and execution checks remain partial. |
| Portable AI for low-spec Windows PCs | Partial | Package and test offline CPU operation, resource limits and model discovery on a clean PC. |
| Editing quality against Sol and Sonnet | Missing | Compare equivalent editing tasks and actual results against identified references. |
| Reference searches and public links with consent | Done | Live Wikipedia and public page checks, one approval per lookup, no automatic edits. Optional Brave integration tested with fixtures only. |
| Report potentially harmful Céline behavior | Partial | Report review and copy work. Private receiver tested locally. No live inbox is configured for automatic delivery after approval. |

### Aletheia 0.9.57 · 2026-12-13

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

### Aletheia 0.9.56 · 2026-12-13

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

### Aletheia 0.9.55 · 2026-12-13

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

### Aletheia 0.9.54 · 2026-12-13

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

### Aletheia 0.9.53 · 2026-12-13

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

### Aletheia 0.9.52 · 2026-12-13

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

### Aletheia 0.9.51 · 2026-12-13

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

### Aletheia 0.9.50 · 2026-12-13

Solid #271A29 icon background. Preserved the original A, play symbol and border. Verified rendered pixels, six Windows icon sizes in both executables, temporary install, import and uninstall. All 316 default tests passed. No playback changes.

### Aletheia 0.9.49

110/117 done. Branding release. All 316 default tests passed. Verified both
Windows product names and all six icon resources in [both executables](tests/aletheia-icons.mjs).
The [desktop test](tests/aletheia-branding.mjs) verified the title, version,
browser icon and an existing project. Verified the Installed apps entry,
temporary installation, import with and without FFmpeg, uninstall, help,
pop-out continuity, reference consent and the renamed private report.
No change to playback. FFmpeg, Whisper and the local model remain separate.

### Informal editing requests in 0.9.48

110/117 done (94.0%), six partial and one missing. 316 default tests passed
(149 engine, 80 Classic, 53 Studio, 34 UI). 67 Rust tests ignored by default.
The optional local direction test and [desktop checks](tests/studio-direction.mjs)
ran with a real GGUF model. Pop, energy and hype each raised saturation
and contrast from 100 to 110. Moody set them to 90 and 110. Verified each
through Preview, Keep and Undo. These are color drafts, not timing changes.
Verified no draft or button action for ambiguous sizing, retry, targeted
undo and two negative commands. Verified an affirmative inspector command,
the model worker plan, invalid server plans, lyric grouping, help and pop-out.

Same machine, 3.5 seconds of 1440p120 video per run and a separate clean
720p seek. Callbacks measure the browser and do not prove panel frame rate.

| Version | Startup ms | Browser refresh Hz | Video callbacks/s | Dropped frames | Seek ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0.9.45 | 418.4 | 315.7 | 119.7 | 0/420 | 45.1 |
| 0.9.46 | 434.7 | 296.3 | 117.7 | 0/420 | 41.7 |
| 0.9.47 | 405.1 | 257.2 | 111.7 | 2/420 | 42.6 |
| 0.9.48 | 436.1 | 285.4 | 117.4 | 0/421 | 42.8 |

An earlier 0.9.48 run dropped 0/420 with 118.9 callbacks/s and a 35 ms seek.
No playback changes. The same old 0.9.45 build previously dropped 110/420
at approximately 217 Hz. Investigate refresh and compositor load under
sustained playback. This short test cannot establish a fix.

### Model worker plans in 0.9.47

109/117 done (93.2%), seven partial and one missing. 313 default tests passed
(147 engine, 80 Classic, 52 Studio, 34 UI). 66 Rust tests ignored by default.
Ran the optional live_worker_plan test separately. The [schema tests](engine/src/worker_plan.rs)
decoded and executed all 34 actions on draft fixtures with test speech and
beat sources. The limit is 12 model steps and 16 including prerequisites.
A real local model and [the desktop test](tests/studio-worker-plan.mjs)
verified two edits in one reviewed draft, preview isolation and one Undo.
The loopback server exercised malformed actions, invalid targets, accidental
ducking, a failed second step and a successful mute plus fades. Live model
quality across all actions remains unmeasured. Explicit AI: plan: can force
this path. Plain chat retains built-in commands and legacy model edits.

Rechecked 17 Whisper cues, cancellation, both lyric corrections, local-model
regrouping, docked and popped Stop, help, clip questions and mirrored history.
A clean 720p seek settled in 41.0 ms (1.9 ms cached), alongside 41.7 ms in
0.9.46, 39.1 ms in 0.9.45 and 50.4 ms in 0.9.44. These are single runs.
No playback changes. Sustained 1440p120 remains unresolved.

### Céline cancellation in 0.9.46

108/117 done (92.3%), seven partial and two missing. 309 default tests passed
(143 engine, 80 Classic, 52 Studio, 34 UI). 65 Rust tests ignored by default.
The [desktop check](tests/studio-stop.mjs) observed the real local model PID
before clicking Stop, verified its exit and measured acknowledgement in
115 ms docked and 114 ms popped out with 100 ms polling. Restarting with
a clip question worked. The [speech check](tests/studio-model-speech.mjs)
rejected a stale Stop and cancelled the current Whisper run with no change
to the timeline. A loopback server verified disconnect without a retry.
This does not guarantee a remote host stops computation. UI tests cover
late replies, draft suppression and stale Stop after restart.

The same clean 720p seek settled in 41.7 ms (1.9 ms cached), compared to
39.1 ms in 0.9.45, 50.4 ms in 0.9.44 and about 1565 ms in 0.9.43.
Single samples vary. No playback changes in this build. The 1440p120
issue below remains open.

### Medal playback and model transcription in 0.9.45

107/117 done (91.5%), seven partial and three missing. Keep the expanded
goal open. All 306 default tests passed (141 engine, 80 Classic, 52 Studio,
33 UI). The [Studio speech check](tests/studio-model-speech.mjs) invoked the
local model via AI: and then Whisper Tiny on a known recording. It returned
17 cues with the expected words. Checked grouping, language, lead, alignment,
Preview, Keep, Undo, missing selection and cancellation through cancel_captions.
Classic's real-model adapter and prior songwriting context checks also passed.

[Playback samples](tests/studio-motion-045.json) use the same local 1080p
HEVC Medal recording (~141 fps average) with a 60 fps timeline in a
656 × 368 viewer. No user media is stored in the repo. Each run sampled
15 seconds after startup. Original source playback uses the recording's own
cadence, leaving output settings unchanged. The viewer scales to fit.
Video callbacks and canvas submissions represent different pipeline stages.

| Version | Picture | Updates per second | Time to sampling |
| --- | --- | ---: | ---: |
| 0.9.42 | 656 × 368 canvas | 30.00 | 1033 ms |
| 0.9.43 | 656 × 368 canvas | 60.06 | 172 ms |
| 0.9.44 | 656 × 368 canvas | 59.99 | 171 ms |
| 0.9.45 | 1920 × 1080 video | 105.00 | 312 ms |
| 0.9.45 plus rendered mix | 1920 × 1080 video | 125.34 | 293 ms |

The new video path reported 6/2121 drops without music and 5/2122 with
a mix. Three pause/resume cycles passed in each release run. An earlier
debug resume timed out once. Muted clock samples for the prepared WAV
differed by up to 1.84 ms. No listening test. The video measurement starts
after 0.1 s of progress, the canvas measurement after two draws.
Multiple clips, compositing and unsupported codecs still require the graph.
Mixed playback uses the graph when no rendered soundtrack is ready.

A separate synthetic 1440p120 repeat showed a substantial limitation.
Interleaved 0.9.44 and .45 runs dropped 110–112 frames out of 419–421 over
3.5 s, unlike the earlier zero-drop .44 measurements. No cause established.
Do not claim universal 120 fps or 100× performance. The 720p settled seek
took 39.1 ms in one run. Recheck frame pacing and caption response.

### Preview latency in 0.9.44

[Raw measurements](tests/studio-motion-044.json) using the
[scrub test](tests/studio-scrub-latency.mjs) at 640 × 360. Times include
queueing after earlier seeks. 0.9.41 and .42 use the three-launch runs
from the 0.9.42 comparison. 0.9.43 has one new run and .44 has three.
The comparison measures time until the frame event, before display.

| Release | Uncached clean 720p seek | Relative to 0.9.44 |
| --- | ---: | ---: |
| 0.9.41 | 1594.7 ms | 31.6× longer |
| 0.9.42 | 1561.4 ms | 31.0× longer |
| 0.9.43 | 1565.0 ms | 31.1× longer |
| 0.9.44 | 50.4 ms | current |

The 1440p120 clip took 225 ms versus 2536.4 ms on .43 in one run each.
Cached 720p seeks were 1.3 ms versus 0.9 ms. Clean frames now use native
decoding with a stricter timestamp gate and JPEG quality 97.
[Pixel comparison](tests/studio-settled.mjs) with .43 measured mean
absolute channel differences of 5.15–10.11 levels on four clean frames.
The captioned still matched exactly, but took 1495 ms versus 1241 ms.
A replacement seek during caption rendering took 904 ms. More work remains
on caption preparation and cancellation before FFmpeg starts. The requested
100× across preview workloads remains unverified.

Direct 1440p120 playback recorded 119.95, 119.71 and 118.27 video callbacks/s,
all with zero reported drops in 3.5 s samples. Prepared Exact with captions
measured 119.71 callbacks/s at 121.3 Mbps with zero drops. Live captions
measured 99.13 canvas updates/s at 656 × 368, previously 99.68. The first
high-rate frame stays on FFmpeg after native startup caused dropped frames.
The Windows tests covered Save and Undo during playback, an empty project,
preview controls and all six pages. 303 default tests plus four real-media
tests passed. Checklist counts remain 106/117, seven partial and four missing.

## High frame rates and lyric phrasing in 0.9.43

| Requested improvement | Studio | Evidence and limits |
| --- | --- | --- |
| 1440p120 playback and higher bitrate | Done | Original has a 2560 × 1440 · 120 fps preset and a 240 Mbps ceiling. Clean compatible clips can play at source quality. Use Prepare Exact preview for composited edits. Measurements below. |
| Existing lyrics in Impact phrases | Done | Both screenshot messages draft shorter phrases. Default maximum three words. The model can also choose one to eight words. Original words and cue boundaries survive. Interior times are estimated. |

The expanded list is 106/117 done (90.6%), with seven partial and four missing.
The original Classic list is complete. Default promotion remains open.

### Windows tests in 0.9.43

The [motion test](tests/studio-motion-rate.mjs) uses a six-second 2560 × 1440
H.264 motion fixture with AAC audio at 120 fps and 99.3 Mbps video. Numbers
are single 3.5-second samples from the Windows WebView on a Ryzen 9 5900X
and Radeon RX 7800 XT with the desktop set to 1920 × 1080 at 320 Hz.
The video is decoded at its own resolution and fitted to the monitor.
The earlier releases used CPU canvas submissions. The continuous video
path uses video frame callbacks and playback quality counters. These measure
different stages and do not establish physical panel output or an overall
app speedup. Lower frame rate sources do not gain new motion.

| Studio and sample | Frame size | Rate per second | Time to sample (ms) |
| --- | --- | ---: | ---: |
| 0.9.40 canvas | 642 × 360 | 30.25 | 295 |
| 0.9.41 canvas | 656 × 368 | 29.98 | 302 |
| 0.9.42 canvas | 656 × 368 | 29.96 | 356 |
| 0.9.43 direct | 2560 × 1440 | 119.68 | 379 |
| 0.9.43 live captions, canvas | 656 × 368 | 99.68 | 257 |
| 0.9.43 prepared captions | 2560 × 1440 | 119.70 | 380 |

[Raw samples](tests/studio-motion-043.json). Startup uses different thresholds
for canvas and video (two draws or 0.1 seconds of movie time). Prepared time
excludes the initial offline render. Both continuous paths reported 420 frames
and zero drops. FFprobe confirmed 720 frames at 120/1, H.264 at 121.3 Mbps
with AAC. Luma differences confirmed visible caption pixels at 2 s.
Changing to 720p removed the cache file. Reapplying the preset and undoing it
passed. 4× showed a 240 Mbps ceiling. The actual bitrate varies by content.
Live overload resync reduces cadence if the graph falls behind audio.

The [lyric test](tests/studio-lyric-phrasing.mjs) used a six-word cue.
Both screenshot requests drafted two phrases of three words. The installed
GGUF model selected a two-word limit for “AI: Regroup my captions into pairs
of words”. Preview, Keep and Undo preserved the source text and outer times.
Tool confirmations are templated. The broader command and model work remains
open. Default tests passed (138 engine, 80 Classic, 50 Studio, 33 UI).
The Windows run also covered transport settings, all six pages, help, clip
facts, Review and chat pop-out history.

### Motion refinement in 0.9.42

Rei chose a small bounce modeled on [Cuberto's Liquid Tab Bar](https://dribbble.com/shots/12237244-Liquid-Tab-Bar).
A single droplet lifts the plain tab and falls back. The selected panel gets
an outline and a faint tint. No new panel labels, lens highlights or persistent
animation. Pulling sideways reorders the tabs without triggering the drop.

Other Cuberto references and how they informed Studio's controls

| Reference | Adaptation in Studio |
| --- | --- |
| [Music Player Interaction](https://dribbble.com/shots/5020538-Music-Player-Interaction) | Play changes to Pause within the same button in 140 ms. Its accessible name follows playback state immediately. |
| [Emotional Slider](https://cuberto.com/blog/emotional-slider-animation-in-after-effects/) | Accent the volume or scale readout while adjusting the preview slider by pointer or keyboard. Keep the number and slider in place. |
| [Fluid Card](https://cuberto.com/blog/fluid-card-animation-after-effects/) | Preview settings and Céline suggestions open from their buttons with a 3 px movement. The controls work immediately. |

Motion uses local SVG and CSS. Reduced motion disables the pull effect
and transitions. [Desktop tab tests](tests/studio-workspace.mjs) cover
release, reordering, placement, and reduced motion. [Transport checks](tests/studio-preview-settings.mjs)
verify both icon shapes, preview controls and page navigation.

292 default tests passed (134 engine, 80 Classic, 45 Studio and 33 UI).
The release passed Windows desktop gesture, transport, mirrored chat,
reference consent, report preview, install, FFmpeg and uninstall checks.
For reliable recordings, use one desktop session and capture the full
WebView. Some attempts using a cropped capture lost the drag during
recording. The separate gesture test passed.

### Scrub latency in 0.9.42

[Remeasured all four releases](tests/studio-scrub-042.json) using the
[same test](tests/studio-scrub-latency.mjs) and 720p source, requesting
640 × 360. Each row shows three launches, 18 warm drag samples and
three settled and cached samples. All times are medians in milliseconds.

| Studio | Drag | Change in 0.9.42 drag time | Uncached Exact | Cached Exact |
| --- | ---: | ---: | ---: | ---: |
| 0.9.39 | 10.60 | 7.5% more | 1490.2 | 0.9 |
| 0.9.40 | 13.00 | 12.3% less | 1587.6 | 0.9 |
| 0.9.41 | 12.75 | 10.6% less | 1594.7 | 1.0 |
| 0.9.42 | 11.40 | current | 1561.4 | 1.6 |

The current release's per-run drag medians range from 9.95 to 12.85 ms.
Run-to-run variation overlaps all four versions. This comparison does
not establish a general improvement in speed. Cached Exact took longer
in this sample. Uncached Exact still takes roughly a second and a half.

### Workspace refinement requested after 0.9.40

| Additional requirement | Studio | Verification |
| --- | --- | --- |
| Quiet suggestions, slimmer frame and liquid page tabs with a choice of sides | Done | [Desktop gesture test](tests/studio-workspace.mjs) exercises all six pages on both sides, reordering, neutral release, keyboard and menu alternatives, restoring chat, 125% scale and reduced motion. |

The latest request allows panel replacement when the user chooses it.
Normal clicks still switch pages. Right-click a tab for placement or reset.
The active drop target follows the receiving panel. The stretching tab uses
one SVG path, with no full-window filter. Reference designs included
[VS Code's side panels](https://code.visualstudio.com/docs/configure/custom-layout)
and [Varun Vachhar's fluid shape examples](https://varun.ca/writing/metaballs/).

The 0.9.41 release passed 292 default tests (134 engine, 80 Classic, 45 Studio
and 33 UI). Svelte found zero warnings or errors. The desktop checks passed
119 help targets, clip facts, interview drafts and Review, composer and chat
continuity across pop-out, consent and live link checks, recorded speech with
Whisper, missing music, preview settings and page navigation. Singing
accuracy remains unmeasured. A Media duration check timed out while a second
Studio instance was recording the gesture demo. It passed twice separately,
including with the original timing. The cause was not established.

The x64 NSIS install, launch, missing FFmpeg message, import with FFmpeg on
PATH and uninstall passed. No separate WebView2Loader.dll was needed.
The unsigned installer does not supply FFmpeg or AI runtimes.

### Scrub latency in 0.9.41

[Raw samples](tests/studio-scrub-041.json) from the [desktop test](tests/studio-scrub-latency.mjs).
Three launches per build, six warm scrub requests per launch, 720p source,
640 × 360 preview. Values are medians in milliseconds. The final two
columns each have just three samples per build.

| Studio | Drag | Change in 0.9.41 drag time | Uncached Exact | Cached Exact |
| --- | ---: | ---: | ---: | ---: |
| 0.9.38 | 13.75 | 17.5% less | 1630.2 | 2.8 |
| 0.9.39 | 10.75 | 5.6% more | 1540.5 | 2.5 |
| 0.9.40 | 12.70 | 10.6% less | 1552.9 | 1.8 |
| 0.9.41 | 11.35 | current | 1539.0 | 0.9 |

All four builds had slower third runs. The current build's round medians
were 10.50, 10.30 and 14.25 ms. Differences are sensitive to system load.
These results cannot establish a whole-app speed improvement.

### Windows checks for 0.9.40

See [user guide](CELINE-REFERENCES.md) and [desktop test](tests/studio-references.mjs).
Live “film editing” search and public HTML title extraction worked. Tested
rejection without permission, Cancel, repeat consent, local IP rejection,
preserved Preview, Keep and Undo, and mirrored results. Verified the exact
fields passed to a test clipboard in an isolated WebView. No real report
was sent. The [optional private inbox](tools/celine-inbox/README.md) passed
its local synthetic submission, field validation and read-denial test.

288 default checks passed (134 engine, 80 Classic, 45 Studio, 29 UI).
The opt-in network test and Node receiver test passed separately. Svelte
reported no errors or warnings. No Brave key was available for a live test.

The new globe initially intercepted the model settings spotlight. Targeting
the settings button by its accessible name fixed it. All 119 help targets
and the dedicated no-dialog regression passed on the rebuilt executable.
Checked six pages, interview drafts, pop-out continuity and the matching
installed binary. The installer test verified import with and without FFmpeg
and removed the temporary install. The local model returned one original
lyrics draft. Whisper produced three timed cues from the selected audio
track on a speech-over-music fixture.

### Windows checks for 0.9.39

Classic now uses Studio's engine planner and workers. The [interview check](tests/studio-interview-drafts.mjs)
ran with and without music. Asking for a five-second vertical promo, captions
and quieter music under dialogue produced a 4.55 s draft with three clips,
five cues, a 25% ducking level and eight review checks. Undo restored the
original project. The same request previously triggered music transcription.

Whisper used the main song and selected track in both clients with a spoken
fixture over music. Missing music gave guidance in Studio. Singing accuracy
and model-requested transcription remain unverified. A separate local model
request for original lyrics returned one draft. All 119 help destinations,
six pages, empty-monitor regressions, Exact playback (150 frames in 4.978 s),
mix and dialogue drafts passed. Setup installed the matching executable
without a separate loader DLL. Import reported absent FFmpeg and succeeded
with FFmpeg on PATH. The test installation was removed.

278 default checks passed (134 engine, 80 Classic, 40 Studio and 24 UI).
The opt-in Classic Whisper test passed separately. Svelte reported no errors
or warnings.

### Windows checks for 0.9.38

[Empty monitor](tests/studio-empty-monitor.mjs) covers Save while playing,
Delete, Undo of the only import, Redo, New, ignored key repeats and an
unchanged save. [History stress](tests/studio-history-stress.mjs) checked
all 150 individual transitions over 75 Undo/Redo pairs on a silent clip.
The last restore loaded a full picture. Ctrl+S saves and Ctrl+Z undoes.

[Long playback](tests/studio-long-playback.mjs) sampled three 48-second
1080p sources. WebView2 now paints the Exact MJPEG stream onto one reusable
canvas. All 13 picture samples differed. Between seconds 5.08 and 128.63
Studio published 2,965 frames with zero gaps at 24 fps. Private memory
across the process tree fell 94,146,560 bytes, compared with growth of
417,492,992 on 0.9.37. After warmup, ten reopens added 62,517,248 private
bytes and 182,720 bytes of collected JS heap, below the 96 MiB and 8 MiB
limits. The separate 144-seek cache test retained 48,892 JS heap bytes.

[Scrub latency](tests/studio-scrub-latency.mjs) measures the time to a
native draft event when a different Exact frame started 45 ms earlier.
In consecutive release runs, the six-sample median on the 720p fixture
fell from 1,111.35 ms on 0.9.37 to 13.2 ms on 0.9.38. An earlier baseline
was 199.25 ms. Timings depend on load. Settling at a new Exact position
took 1,547 ms and a cached repeat took 2.5 ms. This measures one operation.

One earlier candidate timed out restarting from End. The final executable
passed four video transport runs plus audio-only and stacked effects at
150 frames each. Windows also passed the six-page editor suite, keyboard
and file-dialog routes, all 119 help targets, live LRCLIB lookup and a
local model request with a draft. Whisper used the correct main song and
selected track on speech mixed with music. No song produced guidance and
no draft. This does not measure transcription accuracy on sung vocals.
The installer matched the portable build and uninstalled cleanly.

### Windows checks for 0.9.37

The requested playback scope changed to Exact only. The former mode button
is a fixed label in the same position. Earlier Fast results below describe
previous versions. Native decoding remains available for simple scrub drafts.
The browser layout demo has a simulated clock. Desktop timelines use FFmpeg.

The shared graph test in [render.rs](engine/src/render.rs) compares
temperature, tint, gamma, posterize, duotone, pixelate, neon edges, grain,
RGB split and styled captions together. The live and export effect chains
match at identical dimensions and frame rate after normalizing scaling flags.
Live preview renders at monitor size and up to 30 fps. Export still uses
the selected resolution and frame rate. Preview JPEGs can differ from
the final encoded video.

[Save and history](tests/studio-empty-monitor.mjs) reproduced a stale
picture and active Pause control on an empty timeline in 0.9.36. Version
0.9.37 passed Save during playback, deleting the final clip, saving again,
Undo, Redo while playing and New. Each empty state stopped the backend and
cleared the image. [Exact transport](tests/studio-exact.mjs) delivered
150 frames in five seconds on video, audio-only and stacked effects projects.
Native draft requests on the 720p sample took a median 10 ms warm.

The two-minute three-source 1080p test met the frame threshold, but tree
private memory rose by 417,492,992 bytes. Investigate per-process usage and
check reopening. A queued native scrub behind an uncached Exact render
took 161–214 ms in six trials.

### Windows checks for 0.9.36

[Help](tests/studio-feature-help.mjs) matched 119 distinct Céline requests to
visible targets in Windows WebView2. The project had a clip, a song, an extra
track and captions. This verifies the canonical names with prerequisites met.
[Speech search](tests/studio-speech-jumps.mjs) checked zero and nonzero
timecodes, ranked matches, navigation and stale results after a split. On
a clip without captions, Whisper tiny found “blue bird” at 3.74 s and
the viewer jumped to frame 22 of second 3 at 30 fps.

[Interview edits](tests/studio-interview-drafts.mjs) shortened a 10 s clip
to 9.7 s after filler removal and 9 s after a range cut, preserving cue
timing. A 4.55 s promo opened on the chosen quote at 2.9 s in the source.
[Editing drafts](tests/studio-editing-drafts.mjs) checked volume, ducking,
20 clips on detected beats, monochrome, 1.5× speed, eight dialogue cues
and a 4.68 s vertical promo without supplied captions. Both promos used a
3.17× center crop. Preview, Keep and Undo passed. Recorded music returned
three timed lines from speech over music. Sung lyrics still need evaluation.

All six pages, preview settings and the Céline pop-out passed repeat checks.
The installed app matched the portable executable. It launched without a
loader DLL or FFmpeg, reported missing FFmpeg on import, imported the same
video with FFmpeg on PATH and uninstalled cleanly.

### Windows checks for 0.9.35

[Project tools](tests/studio-project-tools.mjs) exercised rename and undo,
File → Deliver and Quit, reopening a legacy warning report, renaming a
recovery draft without changing the project, active-draft protection and
confirmed removal. The Inspector test created a timed range, changed it to
0.43×, selected frame blending, removed and restored the range, then created
a velocity ramp. [Céline](tests/studio-timeline-help.mjs) revealed the
speed controls as well as the monitor settings.

[Media pool](tests/studio-media-pool.mjs) filtered by type and name, selected
two instances of the same clip, dragged a copy to the timeline, undid it and
sent desktop video drops. Cancel and an invalid probe left the open project
alone. Adding the clip and starting a project from it preserved the previous
unsaved edit in Recovery. [Preview settings](tests/studio-preview-settings.mjs)
measured song gain at 0.425 and 0.85, checked mute, scale reset, Exact playback
and navigation at 800 px. [Neon tests](studio/ui/tests/spatial.test.mjs)
check blur weights, pulse timing, pass order and resource cleanup. Two sampled
rows on a 720p palette differed from Exact by 2.70 channel levels on average.
Eight of 3,846 values differed by more than 24, with a peak error of 87.
The check does not establish equivalence for motion or stacked effects.

AMD AMF on the RX 7800 XT produced 1280×720 H.264 at 48 fps with AAC.
FFprobe confirmed h264_amf and a full FFmpeg decode passed. The recorded
music shortcut used Whisper and returned three timed lines on the mixed
speech fixture. Sung-vocal accuracy remains unverified.

[Transport and file keys](tests/studio-transport-keys.mjs) covered J/K/L,
Space, I, Ctrl+comma, Escape, Ctrl+wheel, fit, Ctrl+N/O/I, Backspace and
Delete. A focused search input kept editing keys. The Windows harness used
DOM keyboard events, WebView pointer input, real Windows Open, Import and
Save As dialogs, and a [targeted Alt+F4 system key](tests/studio-window-close.ps1).
The editor suite navigated all six pages, typed timecodes, stepped frames,
tested Home/End and arrow keys, and used zoom, focus, help and action search.
The keyboard suite exercised split, history, save, F11 and A/B/N.
[Viewer modes](tests/studio-window.mjs), [timeline](tests/studio-timeline.mjs),
[trim and fade](tests/studio-timeline-media.mjs) and [lyric groups](tests/studio-lyric-groups.mjs)
covered Alt+P, Escape, copy, paste, duplicate, undo/redo, Alt+drag, Ctrl+A
and Delete. A repeat run exposed persisted lane heights in the test profile.
The group test now resets them and passed twice on the same profile.

[Playback and reopening](tests/studio-long-playback.mjs) initially found
about 118 MiB more private memory across the process tree after ten reopens.
A 50-reopen diagnostic showed the editor process rise from about 8 to
97 MiB in the first batch and stay near that level. The viewer now releases
old sources and avoids requesting draft decoding on a new session. On the
rebuilt 720p test, 1,463 frames decoded in 60.945 seconds with zero dropped.
Ten project reopens after warmup reduced private bytes by 8,929,280 overall.
The WebView heap grew 214,788 bytes after collection. These results cover
the test clip and hardware only.

The per-user NSIS installer matched the portable executable byte for byte
and uninstalled cleanly. No adjacent loader DLL was needed. On a PATH
without FFmpeg, Studio launched and reported the missing tool on MP4 import.
Restoring FFmpeg made the same import succeed.

### Windows checks for 0.9.34

The [lyric group test](tests/studio-lyric-groups.mjs) dragged a selection
over two cues and moved them past an unselected third cue. Batch delete
kept the third cue intact. Stretch to 150%, alignment, selection, undo,
redo and lyric locking passed. Cancel left both lane heights unchanged.
Apply set them to 220 and 64. Undo restored the project flags together.
The [Céline test](tests/studio-timeline-help.mjs) located the actual lyric
timing, Select visible, Follow, Track settings and Source in controls.
Whisper, the recorded-music shortcut, review, clip queries, pop-out, both
timeline scripts, six-page smoke and temporary installation passed. The
Whisper fixture used speech over music. Accuracy on sung vocals is unverified.

### Windows checks for 0.9.33

[Timeline media checks](tests/studio-timeline-media.mjs) sampled the Windows
canvas on a silent 6 s source trimmed to 1–5 s at 2×. Red, green and blue
dominated the expected samples. Pointer input changed the clip fades to
0.5 s and 1 s, adjusted an audio fade to 1 s and tested undo/redo. A trim
released without an intermediate pointer move advanced the source by 0.5 s
for a 0.25 s timeline move. Overview seek, pan and Follow passed.
The existing timeline and six-page regression tests passed.

### Windows checks for 0.9.32

The Windows timeline test in tests/studio-timeline.mjs exercised both gap
gestures, overlapping video layers, targeted cut/join, track changes,
detach, unmute, copy/paste, duplicate and undo/redo. The six-page smoke
test passed on the same executable. The NSIS install matched the portable
binary and passed uninstall. Studio opened with FFmpeg absent from the test
environment. Importing an MP4 reported missing FFmpeg. Restoring FFmpeg
to PATH allowed the same installed app to import the same file.

### Windows checks for 0.9.31

The Céline shortcut in tests/studio-recorded-lyrics.mjs returned the known
recorded words in three timed cues. The model-writing path stayed idle.
The test used speech over synthesized backing tones, not a real sung performance.
Keep changed the timeline and Undo restored the previous lyrics. The same
checks passed with an explicitly selected audio track. Without a music source
Céline asked for one. The six-page regression, Céline pop-out, clip questions,
review checks, help and temporary install/uninstall passed.

The queue label matched ffprobe on two 1280 x 720, 48 fps H.264/AAC outputs.
Both the AMD and CPU files decoded without error. The separate export
integration test also verified AMF at 128 x 128. CPU fallback on unavailable
hardware was exercised on 0.9.30. The 0.9.31 queue test simulates a failed
GPU attempt switching to CPU and resetting progress.

### Windows checks for 0.9.30

At 511c122, the WebView played a 1280 x 720 moving clip with pixel size 16
and RGB split 15. The video decoder reported 53 frames and zero drops over
2.22 seconds. This counter measures decoding only. Losing the WebGL context
during playback switched the viewer to Exact and resumed playback.

On a static 720p palette, two horizontal monitor rows provided 3,846 channel
samples per comparison against settled Exact. Mean absolute differences on
the 0-255 scale were 4.72 for pixel size 29, 3.97 for RGB split 24 and 5.18
for both. Peak differences reached 122. Check edge alignment, chroma sampling
and other source resolutions before claiming a match.

On 0.9.30, Fast combined pixelation, RGB split and grain on moving 720p
video. The decoder reported 53 frames with zero drops over 2.20 seconds.
Forced WebGL context loss resumed in Exact. On a gray clip with grain 60,
the absolute difference in per-channel standard deviation between Fast and
settled Exact was below 1 level at 180p, 360p, 720p and 1080p in the test
window. Grain 20 and 100 at 360p differed by up to 1.92 levels. This checks
intensity, not identical noise patterns or accuracy on all color profiles.

Windows QA selected the Save button by class and name within the test
process because multiple controls share automation ID 1. Before 0.9.30, queued exports
produced H.264 with AAC at 48 fps via NVIDIA at 1280 x 720 and CPU fallback
at 128 x 128, confirmed by ffprobe. Ctrl+Shift+S created a separate two-clip
project. Undo and Ctrl+S updated that copy and left the original unchanged.
The final 0.9.30 run repeated Save As and decoded both full five-second
exports without errors. Both used libx264. The NVIDIA-specific assertion
failed at 720p and an independent FFmpeg probe returned CUDA_ERROR_NO_DEVICE.
Recheck hardware encoding on the release build with an available NVIDIA GPU.

Work order: Audio, Deliver, Look, Lyrics, Preferences, Céline, Exact playback,
scrubbing/native decoding, installer, then full regression and release checks.
Keep the existing Studio layout, default palette and typography. Add controls
inside the current page, panel and menu patterns. Record any Classic layout or
color change that would conflict with that rule. Remove the preview designation
only when the gaps and outstanding Windows verification have been addressed.
