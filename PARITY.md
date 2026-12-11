# Sl-Envy Studio parity

Reference: Classic 0.9.9. Audit baseline: Studio 0.9.18 (`51ed562`), which includes
the two PC commits after remote `studio-0.9` (`f32a5a1`). The local 2026-12-09
handoff describes 0.9.3, so the audit also uses the current source and
[`tests/VALIDATION.md`](tests/VALIDATION.md). Status includes Studio 0.9.19
Audio and 0.9.20 Deliver changes.

**Done** means the equivalent action is wired through Studio's UI and backend.
**Partial** means some behavior, controls, shortcuts, or required verification
are outstanding. **Missing** means Studio has no corresponding workflow.
These are source-level findings. Windows runtime results are tracked below.
Studio is still a preview build.

## Shell and project files

Classic inventory: [menu bar and project actions](src/main.rs),
[action search and shortcut help](src/palette.rs),
[draft recovery](src/recovery.rs).
Studio: [shell](studio/ui/src/App.svelte), [File menu](studio/ui/src/lib/FileMenu.svelte),
[action search](studio/ui/src/lib/Palette.svelte), [project commands](studio/src/main.rs).

| Classic feature | Studio | Evidence or remaining work |
| --- | --- | --- |
| File menu and window controls | Partial | File, drag, minimize, maximize and close exist. Project-name editing and File menu Deliver and Quit actions are absent. |
| New, open native JSON, save, save as, dirty status | Done | File menu, toolbar and project commands. |
| Open or drop legacy `.lyricsproj` and show conversion report | Partial | Open/drop and conversion wired. Conversion notices are transient. Provide a report the user can reopen. |
| Reopen autosaves, rename them and remove them | Partial | File menu and start panel reopen drafts. Recovery manager operations are absent. |
| Edit menu actions | Partial | Toolbar, Tools and search cover undo/redo, split and preferences. Select all lyrics is absent. |
| View menu actions | Partial | Inspector, viewer focus and fullscreen exist. Media pool visibility, Lite preview semantics, ambient and reduced-motion settings are gaps. |
| Playback menu actions | Done | Transport, shortcuts and search offer playback and navigation. |
| Workspace tabs and guided Back/Next navigation | Partial | Media, Edit, Audio, Lyrics, Look and Deliver exist. Guided/narrow-window navigation is outstanding. |
| Help menu, keyboard reference and version | Partial | Version badge and shortcut hints exist. The keyboard reference and its `?` shortcut are absent. |
| Ctrl+K action search, keyboard results and selection | Partial | Search and keyboard results exist. Fit and shortcut reference entries are absent. |
| Startup and app/preview fullscreen | Partial | Startup animation and window fullscreen are wired. Verify startup orb parity and add isolated viewer fullscreen. |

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
| Media pool filters, selection, drag to timeline and replace-or-add prompt | Partial | Media cards and drag work. Filters, explicit selection and replace choice are absent. |
| Medal detection, folder choice, bookmarks, filename/game filter, preview, multi-import | Done | Library page and commands. |
| Medal duration filters and cached duration badges | Missing | Studio list filters by filename and game. |
| Play/pause, frame stepping, scrub, start/end and one-second jump | Done | Viewer and shell transport. |
| Type a timecode, set preview volume/mute and preview scale | Missing | Viewer shows the timecode and offers Fast/Exact. |
| Click a caption, context-edit it, drag/reset caption placement | Missing | Viewer draws the caption and timeline opens the Inspector. |
| Timeline seek, clip/item move, trim edges and blade | Done | Timeline pointer handlers and shared edit and drag commands. |
| Clip cut, join, duplicate, copy/paste, delete, layer raise/lower | Partial | Cut, join and delete are available. Duplicate, copy/paste and explicit layer raise/lower are absent. |
| Clip/source properties: speed, source range, timeline position, audio mute | Partial | Speed and mute are editable in the Inspector, source range is read-only there, and position and trim are edited on the timeline. |
| Duration/speed ramps, velocity ramp, local slow motion and frame blending | Partial | Existing timed slow ranges display on the effects lane. Classic creation and detailed editing controls are outstanding. |
| Gap hover/seek, double-click and close gaps | Partial | Empty-space seeking and Close gaps tool exist. Classic's gap-specific double-click action is absent. |
| Waveform, video filmstrip and visual fade handles | Partial | Waveforms and thumbnails are present. Per-item fades are numeric; validate filmstrip sampling and add Classic fade gestures. |
| Ruler, overview, zoom/fit and follow | Partial | Timeline ruler and scrolling/zoom exist. Verify follow behavior and add Classic overview and zoom/fit shortcuts. |
| Snap edges/playhead, bypass, beats | Done | Timeline snap, Alt bypass, beat markers and snap-to-beat. |
| Detect beats, cut on 1/2/4 beats and snap existing cuts | Done | Tools and shared project edits. Windows worker smoke test is outstanding. |
| Show tracks, mute video/audio, lock lyrics, mix game audio | Done | Tools checkboxes and shared project flags. |
| Track settings and adjustable lane heights | Partial | Switches exist. Dedicated staged settings and separate lane heights are absent. |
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
| Mute video sound or detach to an audio track | Partial | Video Inspector can mute a clip. Detach is absent. |
| Music ducking enable, level, ramp and caption-derived ranges | Done | Audio applies the shared ducking model. Fast preview handles both ramps and Exact shares the export mix. |
| Mix gameplay under music and stop at the last audio/video item | Done | The mixer exposes both switches. Export end is marked independently from the editable tail. |
| Detect beats from music on the Audio page | Partial | Audio and Tools run the detector on the active music source. Classic's selected-track beat source remains outstanding. |
| Generate lyrics from the selected audio track | Missing | Studio supports project dialogue and main-song transcription paths. Selected audio track is unavailable. |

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
| Whisper source, model, language, mode, lead-in, alignment, cancel and apply | Partial | Tools generates dialogue captions. Preferences exposes Whisper options. Add the Lyrics entry point, source selection, review/apply flow and real-worker verification. |
| Add/edit/delete captions and edit in/out | Partial | Single cue text and times editable in Inspector, and selected cue can be deleted. Add line and in-page editing are absent. |
| Multi-select, marquee, select all, merge and batch delete | Missing | Studio selects one cue at a time. |
| Confidence/review filters, line audition and mark reviewed | Missing | Published-lyrics corrections are separate from Classic's local review tools. |
| Correct lyric timing, shift selected/all, stretch and retime | Missing | Studio can edit one cue's start and end. |
| Published-lyrics lookup, alignment, review and one-undo corrections | Partial | Studio adds LRCLIB lookup and per-correction selection. Live lookup remains unverified. |
| Text font/weight/case, fill, spacing, line layout and positioning | Partial | Size, bold, italic, uppercase, color and margin exist. Font choice, layout and full text placement are absent. |
| Outline, shadow, neon glow, panel/background, shading and foreground depth | Partial | Basic outline, shadow and glow exist. Text cards, foreground depth and the rest of Classic's styling options are absent. |
| Built-in caption presets, scopes, saved/imported looks, assign/mix looks | Missing | Studio quick looks grade the picture. Caption-look authoring and management are absent. |
| Per-line style and overrides, timed lyric styles | Missing | Existing styles can be read through the shared render path. |
| Caption animation, lyric keyframes and canvas placement | Missing | There is no Studio authoring UI. |
| Stackable text effects and presets | Missing | Exact rendering retains project data and the timeline shows effects. Studio cannot author them. |
| Picture grade, transforms, film effects and grade presets | Partial | Basic grade sliders and four quick looks. Remaining Classic grades and adjustments include gamma, transforms, grain, RGB split, sharpening and vignette controls. |
| Stylize, neon edges, impact presets, timed adjustments and motion blur | Partial | Existing effects display on the lane. Editing and creation of the full Classic effects set are absent. |
| Chroma key, color sampler, matte modes, mask trace and mask animation | Missing | Shared render model retains them. Studio has no editor. |
| Gameplay subject and weapon/hand mask generation, progress and cancel | Missing | Studio can render supported saved masks. There is no mask-generation UI. |
| Image overlays: position, size, opacity, timing, fade and animation | Partial | Import, drag and basic Inspector controls exist. Overlay keyframe editing is absent. |
| Cinematic bars: create, adjust ranges and enter/exit animation | Partial | Tools creates bars and the timeline exposes existing ranges. Height and animation authoring remain. |

## Deliver

Classic inventory: [queue and export inspector](src/main.rs),
[encoding settings](src/encoding.rs). Studio: [Deliver UI](studio/ui/src/lib/Deliver.svelte),
[command and worker](studio/src/deliver.rs).

| Classic feature | Studio | Evidence or remaining work |
| --- | --- | --- |
| MP4 export, progress, cancellation, failure and reveal | Done | Deliver uses the shared engine and app-level queue. |
| Render queue, remove pending jobs, history and retry | Done | The queue renders project snapshots in order, exposes recent jobs across page changes and retries the original settings. |
| NVIDIA hardware encoding with CPU fallback | Done | Deliver can request the shared NVIDIA encoder and fall back to CPU. |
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
| Interface scale and accent | Missing | No controls or shared preference application. Preserve the default Studio palette. |
| Start page and Edit media pool visibility | Missing | Studio starts on Edit with the pool. |
| Ambient and reduced interface motion | Missing | No equivalent preference controls. |
| Preview quality and start muted | Partial | Fast/Exact toggle exists. Classic Lite mode and start-muted preference are absent. |
| Arrow-key step and video/audio lane heights | Missing | Studio uses one-frame arrows and fixed lane sizing. |
| Default Whisper model, language, mode, lead-in and alignment | Done | Preferences share relevant JSON fields with Classic. |
| Autosave interval | Done | Studio loads and stores the interval and uses it in the session. |
| Hardware export and restore defaults | Partial | Deliver remembers hardware encoding in Studio. The shared preferences setting and restore defaults are outstanding. |
| Built-in / GGUF / own server, model paths / endpoint / key | Done | Céline settings provide the three backend choices. Real-model smoke test is outstanding. |

## Céline

Classic inventory: [FEATURES, planner and workers](src/celine.rs).
Studio: [chat](studio/ui/src/lib/Celine.svelte), [pop-out](studio/ui/src/CelineWindow.svelte),
[turn handler](studio/src/celine.rs), [shared workers](engine/src/swarm.rs)
and [safety gate](engine/src/safety.rs).

| Classic ability | Studio | Evidence or remaining work |
| --- | --- | --- |
| Feature discovery covering Classic's `FEATURES` entries | Partial | A small command table and abilities reply exist. Port all aliases, help and destinations from the Classic feature registry. |
| Show me where, open exact sections and highlight controls | Missing | Studio can invoke some named actions. Highlighting and precise section navigation are absent. |
| Project facts and clip-targeted questions | Partial | Shared model context knows about the project. Classic routes and deterministic targeting are outstanding. |
| Editing actions, beat cuts, dialogue/music Whisper, looks, volume and ducking | Partial | Workers are wired for several common requests. Compare parser routes and outputs against Classic and verify real audio/model work. |
| Interview promo, select quotes, find speech, remove filler/ranges, reframe and captions | Partial | Shared planner/workers cover common montage requests. Audit Classic plan coverage and behavior with real input. |
| Activity history, step outcomes, target jumps and Review per-check findings | Partial | Studio streams progress steps. Structured results, target jumps and the per-check Review list are absent. |
| Draft preview, Keep and Undo | Done | Shared project history and app events support the draft flow. |
| Chat history, including pop-out and return | Partial | The mounted chat keeps history within that window. Pop-out creates a separate chat instance. |
| Safety gate on model requests and responses, transcript/lyrics treated as data | Done | Studio uses the shared `engine::safety` path. Recheck every model entry when extending the planner. |
| Open-ended chat against a real model | Partial | Backend selectable. Windows launch, chat response and draft behavior need a real-model test. |

## Shortcuts

Classic source: [shell key handler](src/main.rs), [shortcut reference](src/palette.rs)
and [timeline zoom](src/viewport.rs). Studio source: [key handler](studio/ui/src/App.svelte).

| Keys and behavior | Studio | Evidence or remaining work |
| --- | --- | --- |
| Ctrl+S, Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y, Ctrl+K, Ctrl+, | Done | Save, history, search and preferences handlers. |
| Space and J/K/L | Partial | Shuttle keys exist. J steps ten frames in Studio, ten configured seek steps in Classic. |
| Comma/period and Home/End | Done | Frame step and timeline bounds. |
| Left/Right and Shift+Left/Right | Partial | Shift uses one second. Unmodified arrows use a frame and need the Classic preference. |
| S | Done | Split at playhead. |
| Alt+P, F11, Esc | Partial | Viewer focus, fullscreen and selected dismissals exist. Compare Esc in viewer fullscreen and lyric selection. |
| Ctrl+A and Delete in Lyrics | Partial | Single-item deletion exists. Select all and batch delete are absent. |
| +, -, 0 and ? | Missing | Classic zoom/fit and shortcut reference keys are absent. |
| Alt+F4 | Done | Windows window close. |
| Studio additions | Done | Ctrl+N/O/I/Shift+S, Ctrl+B, A/B/N/I, Delete/Backspace. Test alongside the Classic bindings and while typing. |

## Playback, release and verification

| Requirement | Studio | Evidence or remaining work |
| --- | --- | --- |
| Exact preview plus smooth Fast playback | Partial | Both handle audio-only timelines and mixer routing. Fast lacks Exact's FFmpeg limiter. Compare picture and audio output against export. |
| Fast temperature/tint and common spatial/color effects | Partial | CSS approximations in [fastfx.ts](studio/ui/src/lib/fastfx.ts). Check temperature/tint against rendered pixels. |
| Fast gamma, posterize, duotone, pixelate, neon edges, grain, RGB split and text effects | Missing | No corresponding full rendering in the web fast path. |
| Smooth scrubbing and native decoding | Partial | Coalesced FFmpeg frame requests and browser scrubbing are present. Add reusable frames/proxies, measure seek latency and evaluate the native decoder path. |
| One-file Windows release and install | Partial | The PC 0.9.18 MSVC executable uses the static WebView2 loader. Verify isolated launch and produce/test the single-file installer. |
| Every page and shortcut on Windows | Partial | Source review done. Run the desktop pass with a project containing audio, video, captions and an image. |
| Undo/redo, timing, stutter and memory | Partial | Existing checks provide a baseline. Add regression tests for fixes and run repeated edit/play/scrub cycles. |
| LRCLIB, Whisper and Céline with real data | Partial | Live results are pending. |

Work order: Audio, Deliver, Look, Lyrics, Preferences, Céline, Fast effects,
scrubbing/native decoding, installer, then full regression and release checks.
Keep the existing Studio layout, default palette and typography. Add controls
inside the current page, panel and menu patterns. Record any Classic layout or
color change that would conflict with that rule. Remove the preview designation
only when the gaps and outstanding Windows verification have been addressed.
