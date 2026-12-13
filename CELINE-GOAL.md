# Céline goal for Aletheia

**Active extension to the [Studio goal](PARITY.md#active-goal-extension-for-céline--2026-12-12).**
Baseline 0.9.38, branch `studio-0.9`, commit `1066dde`. Make Céline capable of
using every user-facing Studio feature in natural language, including on
low-spec PCs. Preserve the existing editor layout, colors and type. Retain
the Exact-only timeline and the performance work already requested.

## Reference checks and safety reports · added for 0.9.40

Preserve [the reference and reporting controls](CELINE-REFERENCES.md) in both
chat windows when extending the model. The user must approve the destination
and actual input for each lookup. Keep sources out of executable plans and
model history. Keep reporting voluntary, previewable and separate from Undo.
The private inbox client and receiver require an operator-controlled host to
verify live delivery. Do not assume any reporting relationship with Microsoft.
Test wider web search with a configured key when available. Continue the
project context work at step 5 below.

## Aletheia 0.9.51 selection and phrase checks

Run tests/studio-worker-plan.mjs with the five-second video fixture.
Check a real local two-action request, then split at 1 and 3 seconds.
Select the middle clip with the playhead on the first. Keep must mute
only the middle clip. Undo must restore all three. A loopback provider
then tries an invalid selection, a neighbor, an inverted mute, unrelated
volume and a broad mute. Only the broad mute may be narrowed to the
selection. Check the next prompt for the kept ID. The lyric fixture
in tests/studio-lyric-phrasing.mjs also exercises “pairs of words”
after two earlier three-word proposals.

## Studio 0.9.48 informal edits

The shared planner passes unmatched words on for interpretation. Classic
keeps its previous vocabulary filter in its own adapter. Studio asks for
a target on ambiguous size, retry and undo requests. It offers model
setup and direct command examples when the runtime is absent. A direct
button command must match the whole request after polite phrasing.
The local model chooses a direction and strengths for creative requests.
Rust bounds the adjustments and constructs a preview showing old and new
values. This path changes saturation and contrast only. Unfamiliar wording
can still be misunderstood. Follow-ups need structured draft context.

## Studio 0.9.47 worker plans

Use `AI: Mute clip 1 and set the music volume to 40%` to ask the configured
model for a combined edit. For unusual wording, `AI: plan:` explicitly selects
the [worker schema](engine/src/worker_plan.rs). The standard chat path
still handles legacy edits, transcription options and original writing.
Tool selection uses the model. Rust validates each action and supplies
required transcript, quote, beat and review steps. A failed model worker
discards the entire draft. A navigation plan can only return a result or
seek, without a simultaneous edit. Tested with the real local model and
[loopback responses](tests/studio-worker-plan.mjs). Keep testing semantics
separately from schema coverage. The initial local model response confused
muting with ducking. The action now comes before its arguments and the app
rejects unexpected dialogue ducking.

## Studio 0.9.45 transcription

Both Céline clients dispatch a validated transcribe edit before offering
a draft. Studio now uses a separate Whisper job per chat turn. Classic uses the active Lyrics
tool settings on its worker. Explicit model IDs require an installed match.
The shared tool resolves timeline, dialogue, music, main song or a selected
track. A transcription must be the final step of a single draft and cannot
silently replace individual line edits from that turn. Empty, invalid or
cancelled results leave the original project alone. Model calls remain
behind the request and response safety checks. Test with
[the Studio desktop case](tests/studio-model-speech.mjs) and the Classic
celine_model_transcribes_through_classic_adapter test. See the [0.9.46 Stop results](PARITY.md#céline-cancellation-in-0946).

## What the audit established

On the saved five-second project with video, music and a separate track,
a direct run of [the shared planner](engine/src/swarm.rs) produced these
results. This checks routing before Studio's UI overrides and model calls.

| Request | Result in 0.9.38 |
| --- | --- |
| “Make it pop”, “more energy”, “make it hype”, “give it a moody look” | OffTopic |
| “Make it bigger”, “undo the second one”, “try another” | OffTopic |
| “Sync the cuts to the drop” | Llm. No beat-cut worker in the model schema. |
| “Sync cuts to the beat and add captions” | Dialogue transcription, captions, beat detection, cuts and review already planned. |
| “Transcribe the song”, “write the lyrics from my music” | MusicLyrics already planned. |
| “Undo”, “hey” | Direct history and greeting routes already work. |

The [model schema](engine/src/assistant.schema.json) accepts 20 edit kinds.
The shared planner has 34 step variants. These sets overlap. The counts
do not measure feature coverage. Studio has 14 short UI command mappings.
The 119 tested help destinations show users where controls are. Executing
those commands requires separate tests.

### Studio 0.9.43 lyric correction

Rei's two messages in [the regression test](tests/studio-lyric-phrasing.mjs)
were both interpreted as video impacts in 0.9.42. The planner now treats
shorter lyric lines as an edit of the existing cues. Impact uses up to
three words. The reflow_lyrics model tool accepts limits from one to eight.
Both routes use the same validation, preserve words and outer timestamps,
and estimate inner timings. Refuse locked tracks, undersized cues and splits
that would lose animation keyframes. Never generate replacement lyrics for
this operation. A line with at most three words already meets Impact's limit.

In Studio, prefix a request with `AI:` to skip the quick command planner and
use the configured model path. Keep the request and output safety checks.
Model routing includes constrained tool selection and some fixed replies.
It still needs draft context and better handling of ambiguous requests. Keep quick edits available without a model.

Keep the working music shortcut, selected audio routing, dialogue captions,
clip questions, help highlights, progress, per-check Review, Preview, Keep,
Undo, mirrored chat, GGUF and server options. Preserve the live LRCLIB,
Whisper and local-model checks in PARITY.md. Do not rebuild these from
scratch. Do not treat a successful speech test as proof of singing accuracy.

## Implementation order

1. **Share the planner. Completed in Studio 0.9.39.** [Classic](src/celine.rs)
   and Studio use [the same planner and workers](engine/src/swarm.rs).
   Preserve the Classic Tools adapter, per-part approvals and recorded
   music tests. Interview promos with ducking must retain dialogue captions.
2. **Connect model plans to workers.** Implemented in Studio 0.9.47. Extend the schema and
   [assistant](engine/src/assistant.rs) to return either legacy edits or
   typed steps. Cover all worker steps, including their prerequisites.
   Validate types, ranges, finite numbers, IDs, locks and ordering in Rust.
   Reject unknown commands and invalid targets. Bound work per turn.
   Run accepted plans through the same [worker path](studio/src/celine.rs)
   with progress, review checks, one previewable draft and one Undo.
3. **Run requested transcriptions.** Implemented in 0.9.45. The following describes the original bug and acceptance checks. A direct transcribe-only preview
   returned a true job flag and an unchanged project. The shared chat
   conversion discards the flag. Classic Céline uses that same conversion
   through draft_projects. Its separate legacy chat already reads options.
   Preserve source, model, language, mode, lead and alignment. Run the
   requested dialogue or music job before offering timed results. Never
   substitute original text for recorded words. Handle missing sources,
   locked cues, failure, empty results and cancellation explicitly.
4. **Recognize loose requests.** Implemented for Studio 0.9.48. Keep direct routes for clear edits,
   greetings, history, project facts, navigation and help. Replace the
   EDIT_WORDS cutoff for unmatched nonempty requests with guarded model
   routing. Ask a short clarification for ambiguous targets. If the local
   model is unavailable, explain what can run and how to enable it.
5. **Supply relevant project context.** The shared engine now sends at most
   2 KiB of project data, request and history to chat and worker plans.
   Selection details take priority over timeline samples, including items
   beyond the first 24. The snapshot includes format, audio, beats, ducking,
   current styling, sampled effects and recent offered and kept draft summaries
   as space allows. A draft summary records a past action. It cannot establish
   whether an edit is still applied after manual changes or Undo. See step 8.
6. **Add Stop inside the composer.** Implemented in 0.9.46. Mirror busy and Stop in both windows.
   Scope cancel_celine to one turn. Cancel its Whisper job, kill and reap
   its local inference process, or abort its server request. Do not stop
   unrelated jobs. Ignore late callbacks. Show “Stopped.” and retain only
   validated partial drafts for review. Test immediate restart.
7. **Preserve compatible drafts.** Implemented in 0.9.52. Classic and Studio
   share project_parts. Studio compares changed sections and dependencies
   on completion, Preview and Keep. Conflicts name the affected section.
   Test with tests/studio-worker-plan.mjs, including a manual rename during
   inference, an FPS edit after Preview and conflicting clip splits. The
   16-entry queue is session-scoped. Unrelated changes in the same section
   can still require a new draft. Old timeline review targets expire.
8. **Handle follow-ups.** In 0.9.53 the three example requests passed on
   Windows across both windows. See tests/studio-follow-up.mjs. The model
   receives bounded proposal IDs, status, section names and target summaries.
   0.9.54 adds stable step IDs and guarded reversals for independent edits.
   0.9.55 adds track and main song levels, clip speed and mute. Windows
   checks cover changed selection and stale edits. Retain checkpoint
   guards, per-section conflicts and clarification for ambiguous requests.
9. **Cover every Studio command.** Build an inventory from menus, shortcuts,
   action search, all six pages, timeline and context menus, inspector
   properties, text, video and motion panels, preferences, file commands,
   recovery and export queue. Include all controls beyond the 119 help
   entries. Map each action to a typed handler, prerequisites, confirmation
   behavior, result and test. Share the app's handlers and disabled states.
   Let users navigate and inspect directly. Project edits require Preview
   and Keep, including mutating shortcuts such as Join clips and cinematic
   bars. Retain explicit history commands. For file writes, overwrites,
   exports and destructive operations, use the app's normal dialogs and
   confirmations. No raw shell, arbitrary backend calls or invented success.
   Fail coverage checks when an editor action lacks a mapping or test.
   In 0.9.56 [COMMANDS.md](COMMANDS.md) covers all 57 action-search labels
   and eight additional selection commands. The 39 UI routes accept direct
   user requests only. Project changes use previewable proposals. Windows
   verified dispatch, real chat history actions, beat analysis, clip edits
   and lyric multi-selection. Next audit commands outside the palette and
   exercise remaining enabled and disabled states. The full inventory is
   still open.
   In 0.9.57 the same inventory adds File and Deliver actions. A native
   dialog test rendered a CPU MP4 and exercised SRT draft isolation.
   Verify recovery controls, page operations and
   remaining queue states before closing this row.
   In 0.9.58 Inspector reads and drafts share the manual property
   schema. Five kinds expose 35 writable and three read-only properties.
   The dedicated timed speed panel and other page operations remain
   separate from those generic fields.
10. **Make local AI portable.** Provide a relocatable offline runtime and
    compact quantized model option with relative discovery, version and
    integrity checks, and documented redistribution rights. Include the
    speech and media dependencies needed for the advertised offline tasks.
    Retain the single NSIS installer and versioned portable exe. Document
    any separate offline pack, its size and installation. No developer
    paths, API key, discrete GPU or online service required for local use.
    Keep server use opt-in. Detect available memory and CPU, adapt thread
    count and context, retrieve only relevant commands, and avoid concurrent
    heavy inference on constrained machines. Keep direct commands usable
    without a loaded model. Handle low memory and missing files clearly.
11. **Measure editing intelligence.** Use Sol and Sonnet as quality references
    for editing. Identify the actual versions and access available before
    reporting a comparison. Compare identical prompts and projects on
    intent, tool choice, correct target and timing, visual results, helpful
    clarification, revisions, recovery and undo. Check resulting projects
    and exports alongside replies. Record wins and failures, including
    unsupported actions. Keep comparisons pending without reference runs.
    General intelligence equivalence is unverified.

## Verification and release

- Keep engine::safety on every model input and output, including fallbacks,
  follow-ups, generated labels and text. Treat imported content as untrusted
  data and keep credentials out of model context. Test malformed plans,
  unsafe outputs, prompt-like lyrics, invalid numbers and all step round trips.
- Run the 273 default checks from 0.9.38 and add regressions for every fix.
  Preserve real-model Windows tests with “make it hype” on a populated
  project, beat cuts with captions, song transcription, a follow-up, Stop
  mid-Whisper, local and server cancellation, an unrelated edit during a
  turn, a genuine conflict, a session change and pop-out continuity.
  Verify a model-generated transcribe draft independently of the shortcut.
- Test the portable build from a moved folder on clean Windows with network
  disconnected. Proposed first low-spec test profile is 8 GB RAM, four CPU
  threads and integrated graphics. Measure cold and warm response times,
  memory peaks, CPU, disk footprint, cancellation and playback responsiveness.
  Record actual hardware and distinguish measured support from targets.
- Work in small commits on studio-0.9. Update PARITY.md and the handoff for
  each version. Preserve one versioned app exe and its NSIS setup. Mark the
  expanded goal complete only after all additional requirements are verified.
