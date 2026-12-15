# Aletheia

A Windows video editor for music edits, lyric videos and gameplay clips, with
an in-app assistant (Céline) that operates the editor from plain text.

Created by **Rei** ([HakuRei-1X](https://github.com/HakuRei-1X)). Formerly
Sl-Envy Studio.

## What it does

- **Six pages:** Media, Edit, Audio, Lyrics, Look and Deliver.
- **Exact preview:** one FFmpeg filter graph draws both the preview and the
  export, so what you see is what you export. Scrubbing uses the
  hardware decoder.
- **Lyrics and captions:** Whisper transcription of your own recordings,
  LRCLIB lookup, line reflow that keeps your words, text looks and presets.
- **Looks:** colour grading, blur, glow, tilt-shift, VHS, sketch, echo
  trails, mirror, neon edges, chroma key, cinematic bars, Frame style and more.
- **Export:** H.264/AAC MP4 with NVIDIA NVENC, AMD AMF or Intel Quick Sync, and
  CPU fallback. Platform presets for TikTok, Reels and Stories.
- **Céline:** type what you want ("change the lyric text color to red",
  "mute the selected clip"). She proposes a draft you can preview, keep or undo. Built-in
  commands work without any AI model; an optional local model handles
  free-form requests. Every model request passes a safety check, and model
  output can only act through typed editor actions. Céline does not write
  lyrics.

## Requirements

- Windows 10 or 11, x64, with the WebView2 Runtime.
- **FFmpeg.** The installer includes a shared-DLL FFmpeg build beside
  `aletheia.exe`. The portable exe needs FFmpeg beside it or on `PATH`; a
  shared-DLL build (for example `winget install Gyan.FFmpeg.Shared`) starts in
  about 50 ms, while a large static build takes about a second on every
  preview and every Play.
- Aletheia checks GitHub for a newer release once a day. A green arrow in the
  title bar shows when one is out; nothing downloads or installs until you click it
  (Settings → Interface turns this off). Nothing else is sent.
- The installer includes Céline's AI runtime (llama.cpp), Whisper Small for
  lyrics and captions, and the foreground AI for gameplay masks. Céline's
  model (Qwen2.5 1.5B, 1.1 GB) downloads from her panel the first time;
  Whisper Medium and Large download from Settings when you pick them.
  The portable exe needs these folders (`assistant`, `speech`,
  `foreground-ai`) beside it.

## Build from source

With Node 22 and the Windows MSVC Rust toolchain:

```powershell
npm.cmd --prefix studio/ui ci
npm.cmd --prefix studio/ui run build
cargo build --manifest-path studio/Cargo.toml --release --locked
```

The app is `studio/target/release/aletheia.exe`. `build_studio.cmd` runs the
same steps and keeps local folder paths out of the release exe. Keep Vite's
CSS minification off (the glass effects depend on it).

Installer: copy `ffmpeg.exe`, `ffprobe.exe`, the FFmpeg DLLs, and the build's
`LICENSE` and `README.txt` (as `FFmpeg-LICENSE.txt` and `FFmpeg-README.txt`)
into `studio/ffmpeg-bundle/`, as listed in `studio/tauri.ffmpeg.conf.json`, then
run from `studio/`:

For the full installer, also put the `assistant` (without `model.gguf`), `speech` (with
`ggml-small-q5_1.bin` only), `foreground-ai` and `licenses` folders in
`studio/runtime-bundle/` (see `studio/tauri.runtime.conf.json`), then run:

```powershell
npx tauri bundle --bundles nsis --config tauri.nsis.conf.json --config tauri.ffmpeg.conf.json --config tauri.runtime.conf.json
```

Tests:

```powershell
cargo test --workspace --locked
cargo test --manifest-path studio/Cargo.toml --locked
npm.cmd --prefix studio/ui run check
npm.cmd --prefix studio/ui test
```

## Repository layout

| Folder | Contents |
| --- | --- |
| `engine/` | Shared Rust engine: project model, edits and history, the render graph, export, Céline's planners and safety checks. |
| `studio/` | The Aletheia desktop app: Tauri 2 backend (`studio/src`) and Svelte 5 UI (`studio/ui`). |
| `src/` | Classic 0.9.9, the earlier egui editor kept as a reference. |
| `tests/` | Windows end-to-end checks and fixtures. |

Notes for contributors: [`PARITY.md`](PARITY.md) (feature checklist),
[`COMMANDS.md`](COMMANDS.md) (Céline command coverage),
[`CELINE-GOAL.md`](CELINE-GOAL.md) and
[`sl-envy-handoff/studio-handoff.md`](sl-envy-handoff/studio-handoff.md)
(version history).

## Privacy

Aletheia works offline. It goes online only to check GitHub for a newer
version once a day (Settings → Interface turns this off), to download a
model you ask for (Céline's model, Whisper Medium or Large, from Hugging
Face), and to reach an AI server you set up yourself. Lyric lookups
(LRCLIB) and web references happen only when you ask, and each web lookup
asks for approval first. The local AI server listens only on 127.0.0.1
with a per-session key.

## License and credit

Apache License 2.0, see [`LICENSE`](LICENSE). You may use, change and
share this code freely, including commercially. If you redistribute it or
build on it, keep the copyright notice and the [`NOTICE`](NOTICE) file, and
please credit **Rei ([github.com/HakuRei-1X](https://github.com/HakuRei-1X))**
visibly, for example in your README or About screen.

Using the app is also covered by [`TERMS.md`](TERMS.md) (no warranty, no liability,
you are responsible for your content and for checking AI results); the
installer asks you to agree to it.

The names "Aletheia" and "Céline" (as used for this software) and the
Aletheia logo are not covered by the license. Forks must use their own, and
this software's names and logo may not be used to misrepresent it (see
[`TERMS.md`](TERMS.md), section 10). Contributions are accepted under
[`CONTRIBUTING.md`](CONTRIBUTING.md). FFmpeg is a separate program with its
own license (GPL for the common Windows builds).

## Acknowledgements

Aletheia is made by Rei, with help from AI coding assistants: Anthropic's
Claude, OpenAI's Codex and Google's Gemini 4 Neon (Antigravity). Synced lyrics come from
[LRCLIB](https://lrclib.net); speech recognition is
[whisper.cpp](https://github.com/ggml-org/whisper.cpp); Céline runs
[Qwen2.5](https://huggingface.co/Qwen) through
[llama.cpp](https://github.com/ggml-org/llama.cpp); video is processed by
[FFmpeg](https://ffmpeg.org).
