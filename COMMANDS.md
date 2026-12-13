# Céline command inventory

Aletheia 0.9.56 covers 57 action-search labels, including both states of
toggles and all six destinations, plus eight selection commands. This is
the first part of the full editor inventory. Commands below are built-in
shortcuts for the user's own words. Model replies and reference text
cannot press these buttons. An explicit `AI:` request uses the guarded
model path. No model is required for these shortcuts except transcription.

## Buttons and navigation (39)

The `Ui` handler looks up the current enabled action in App.svelte.
A request for an unavailable action returns an error. The chat response
acknowledges the request. Only the editor can confirm completion.

| Exact labels | Requirement and effect |
| --- | --- |
| New project, Open project | Confirm leaving when undo history is present. Start fresh or open the file chooser. |
| Import media | Open the media chooser. |
| Save project, Save as | With a project open, use the editor's normal save or save-copy flow. |
| Undo edit, Redo edit | Use an available history entry immediately. Numbered draft reversals follow the separate proposal flow. |
| Dark title bar, Light title bar | Switch to the other title bar appearance. |
| Select all lyrics | Requires lyrics. Select all cues and reveal the lyrics page. |
| Play, Pause, Go to start, Go to end, Fit timeline | Use the open project's transport or zoom. |
| Select tool, Blade tool | Choose the timeline interaction mode. |
| Turn snapping off, Turn snapping on | Change edge and playhead snapping. |
| Stop snapping to beats, Snap to beats | Requires a beat grid. Change beat snapping. |
| Inspector, Track settings, Preferences, Keyboard shortcuts, Céline | Open the corresponding panel or dialog. Track settings requires an open project. |
| Focus viewer, Leave focus viewer, Fullscreen viewer, Exit fullscreen viewer, Fullscreen | Use the current viewer or window mode switch. |
| Stop generating captions, Cancel foreground analysis | Only available while the corresponding editor job is active. |
| Media page, Edit page, Audio page, Lyrics page, Look page, Deliver page | Switch to another page. The current page has no switch action. |

## Project proposals (18)

Preview uses a temporary project. Keep checks the affected sections
against the live project and creates one undo entry. Unchanged operations
return no draft. Changing a required source can invalidate a proposal.

| Exact labels | Handler and prerequisites |
| --- | --- |
| Join clips | Tool join. Position the playhead on the first half of a compatible split pair. |
| Cinematic bars | Tool bars. Start inside the project and add a 10% letterbox for up to three seconds, with the editor's 0.1 second minimum. |
| Close gaps | Tool close_gaps. Remove existing video gaps. |
| Split at playhead | Split. Requires a cut inside a clip. Uses the editor's beat snap option. |
| Delete selected | Delete the selected timeline item or selected unlocked lyric cues. |
| Reset caption position | Reset alignment for existing unlocked lyrics. |
| Generate captions | MusicLyrics. Requires an idle editor and audio for Whisper. Keep replaces the current lyrics. |
| Detect beats | Detect. Analyze the selected audio or active music source while idle. Keep replaces markers for that source. |
| Cut on beats, Snap cuts to beats | Tools cut_beats and snap_cuts. Require beats and relevant clips or nearby cuts. |
| Toggle video track, Toggle video sound, Toggle audio tracks, Toggle audio sound | Invert the corresponding visibility or mute flag. |
| Toggle captions, Toggle caption lock, Toggle images, Toggle game audio mix | Invert the project setting shown in the draft. |

## Additional selection proposals (8)

| Exact labels | Handler and prerequisites |
| --- | --- |
| Duplicate selected, Raise clip, Lower clip | Timeline actions on a selected clip, subject to layer limits. |
| Detach audio, Toggle clip mute | Timeline actions on a selected clip with audio. |
| Merge selected lyrics, Mark selected lyrics reviewed, Mark selected lyrics unreviewed | Lyric operations on the current unlocked selection. Merge needs multiple lines. |

## Checks and scope

- `studio/ui/tests/commandCoverage.test.mjs` compares action-search labels with routes. The Rust command tests cover aliases, negation, project dependencies, selection checks and track toggles.
- `tests/studio-commands.mjs` checks dispatch through Windows chat and runs selected edits through Preview, Keep and Undo. Dispatch checks avoid activating file dialogs or changing user files.
- Still to audit individually are controls outside action search, including file recovery, queue controls, inspector properties, page-specific panels, shortcuts and context menus. A mapped label alone does not verify execution of every UI state.
