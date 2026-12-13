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

## File menu and Deliver (0.9.57)

[Workspace commands](studio/ui/src/lib/workspaceCommands.json) lists 31
direct commands and their aliases. They supplement the 0.9.56 labels.
The Rust matcher forwards only the canonical button name and, where
required, a positive list position. The [typed handlers](studio/ui/src/lib/workspaceCommands.ts)
use the current window's project, lists and buttons. The model cannot
supply a path or activate a button. Use the exact phrases below.

| Request | What happens |
| --- | --- |
| Open video | Open the editor's video chooser, then choose between adding and starting a project. |
| Rename project | Open the editor's name dialog. |
| Recent projects, Autosaves, View import report | Show the File menu, recovery dialog or existing legacy import report. |
| Open recent project #2, Open autosave #2 | Use the second File list entry. Confirm its name and path before leaving the current project. |
| Medal clips and bookmarks | Switch to the Media library. |
| Save lyrics (.srt) | With lyrics present, choose the destination in the subtitle save dialog. |
| Quit | Ask before closing Aletheia. |
| Deliver, Show render queue | Open Deliver and bring the queue into view. |
| Original export, TikTok export, Reels export, Stories export, Phone export | Select the same target as the panel button. Switching to a platform selects High and resets bitrate. |
| Small file quality, High quality, Best quality | Select the quality for the next export. |
| Auto bitrate, 1.5x bitrate, 2x bitrate, 3x bitrate, 4x bitrate | Select a multiplier with Original active. |
| Enable GPU encoding, Disable GPU encoding | Save the shared hardware preference. Automatic selection tries supported encoders with CPU fallback. It does not force a specific vendor. |
| Add to render queue | Requires a nonempty timeline and an idle save dialog. Choose the MP4 path with the regular export dialog. Cancelling the dialog queues nothing. |
| Cancel export #1 | Confirm the displayed path for the first running entry if it occupies row one. |
| Remove export #1 | Confirm removing row one if queued, failed or cancelled. |
| Retry export #1 | Confirm retrying a failed or cancelled first row at its existing destination. |
| Show export in folder #1 | Reveal the completed first row in Explorer. |

Queue numbers refer to visible row positions starting at one. The editor
rechecks job identity, path and status before acting. A changed or
unavailable row requires a new request. These commands operate on the
editor's settings and queue. The following edits use Preview and Keep.

| Project proposal | Behavior |
| --- | --- |
| Import SRT | Choose a subtitle file. Replacing the current lines requires Keep. Empty files, locked lyrics or conflicting edits stop the change. |
| Rename project to Demo Mix | Preserve the capitalization of the supplied name. This does not rename the project file. |
| Set output to 720p, 1080p, 1440p, 9:16, 1:1 or 4:5 | Draft one of the six project sizes. |
| Set frame rate to 59.94 fps | Accept 24 through 240 fps, including fractional rates. |
| 1440p 120fps | Propose 2560 × 1440 and 120 fps together as a single undoable change. |

The Rust workspace tests cover matching, invalid rates, combined settings
and stale subtitles. The UI workspace tests cover all handler keys,
disabled queue actions and stale row confirmation. Windows end-to-end
checks live in [studio-workspace-commands.mjs](tests/studio-workspace-commands.mjs).
Additional recovery dialog operations, including filtering, renaming and
deleting autosaves, still need individual command coverage.

## Selection properties (0.9.58)

The built-in Inspector route reads the same property labels, types, units
and limits as the manual editor. It accepts the selected item only. A read
returns text and a write creates a private draft. The original selection
and edited project section determine the target even if the user selects
something else before Keep.

| Request | Result |
| --- | --- |
| Inspect selection | List the selected item's Inspector fields and current values. |
| Read inspector format | Show the clip dimensions and frame rate. File, Format and Length on timeline are read-only. |
| Set inspector speed to 125% | Change the clip's speed to 1.25×. The shared edit engine also limits fades to the new length. |
| Set inspector text to Back to Me! | Replace the selected unlocked lyric's text with the supplied capitalization and punctuation. |
| Set inspector volume to 65% | Change the selected audio track to 0.65×. |
| Set inspector opacity to 35% | Change the selected image opacity. |
| Set inspector range speed to 0.5x | Change the selected timed speed range. |

The field can be a visible label or the internal key. Numbers accept the
property's unit. Seconds are converted to milliseconds for image fades.
An invalid unit, out-of-range value, fractional video track or locked lyric
is rejected. The command grammar requires an explicit Inspector request.
The selected property's descriptor is the source of truth.

| Selection | Editable fields |
| --- | --- |
| Clip (10) | Name, pin timeline position, timeline start, video track, speed, mute, fade in, fade out, source in, source out |
| Lyric (4) | Text, start, end, reviewed |
| Audio (8) | Name, timeline start, source in, length, volume, mute, fade in, fade out |
| Image (10) | Name, start, end, fade, horizontal, vertical, size, rotation, opacity, blur |
| Timed speed (3) | Start, end, range speed |

Rust tests in `studio/src/celine/inspector.rs` check all 38 descriptors
against private drafts and read-only behavior. The webview state tests in
`studio/ui/tests/inspection.test.mjs` simulate failed reads, reused indices
and out-of-order responses. [Windows tests](tests/studio-inspector-commands.mjs)
cover the chat and manual Inspector together.


## Checks and scope

- `studio/ui/tests/commandCoverage.test.mjs` compares action-search labels with routes. The Rust command tests cover aliases, negation, project dependencies, selection checks and track toggles.
- `tests/studio-commands.mjs` checks dispatch through Windows chat and runs selected edits through Preview, Keep and Undo. Dispatch checks avoid activating file dialogs or changing user files.
- Still to audit individually are controls outside action search, including recovery dialog controls, timed-speed panel operations, page-specific panels, shortcuts and context menus. A mapped label alone does not verify execution of every UI state.
