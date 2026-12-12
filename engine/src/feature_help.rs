//! The editing assistant's feature inventory, shared by Classic and Studio.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel { Media, Edit, Audio, Lyrics, Style, Export, Animate, VideoFx, Image }

/// Direct editor actions. Each one calls the same method the menus,
/// buttons and shortcuts call, so validation and enable rules match.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    NewProject, OpenProject, ImportLegacy, Save, SaveAs, ImportMedia, ImportAudio, AddSong, ImportImages,
    ImportLyrics, ExportSrt, Deliver, Autosaves, Medal, Undo, Redo, Split, SelectAllLyrics, Preferences,
    SearchActions, ToggleInspector, ToggleMediaPool, FocusViewer, Fullscreen, LitePreview, AmbientMotion,
    ReduceMotion, PlayPause, GoStart, GoEnd, Back1, Forward1, PrevFrame, NextFrame, Page(Panel),
    FitTimeline, ToggleSnap, ToggleFollow, Tracks, JoinClip, CloseGaps, AddCinemaBars, Track(u8),
    Shortcuts, ExportNow,
}

/// How Céline reaches a feature.
#[derive(Clone, Copy)]
pub enum How {
    /// Runs the action directly.
    Run(Command),
    /// Needs hands-on input: opens the page and points at the control.
    Open(Panel, &'static str),
    /// A setting in the Preferences window: section, then row.
    Prefs(&'static str, &'static str),
    /// Done by asking Céline in words (an edit she plans and proposes).
    Ask(&'static str),
}

pub struct Feature {
    pub name: &'static str,
    pub area: &'static str,
    /// Extra words people use for it.
    pub words: &'static str,
    pub help: &'static str,
    pub how: How,
}

const fn f(name: &'static str, area: &'static str, words: &'static str, help: &'static str, how: How) -> Feature {
    Feature { name, area, words, help, how }
}

use Command as C;
use How::{Ask, Open, Prefs, Run};
use Panel as I;

/// Every tool, menu action, setting and workflow in the editor. The coverage
/// test checks this list against the menus, the command palette and the
/// inspector so nothing is left out of Céline's reach.
pub const FEATURES: &[Feature] = &[
    // File
    f("New project", "File", "start over blank fresh", "Clears the timeline and starts an empty project. Your autosaves stay available.", Run(C::NewProject)),
    f("Open project", "File", "load native json open file", "Opens a native Sl-Envy project (.json).", Run(C::OpenProject)),
    f("Import original .lyricsproj", "File", "legacy lyricsproj old project", "Converts a project from the original app. The original file is not modified.", Run(C::ImportLegacy)),
    f("Save project", "File", "save ctrl s", "Saves the project (Ctrl+S).", Run(C::Save)),
    f("Save as", "File", "save copy native json", "Saves the project under a new name.", Run(C::SaveAs)),
    f("Import media", "File", "import video footage add video open video clip", "Adds video files to the Media Pool and the timeline. You can also drag files onto the editor.", Run(C::ImportMedia)),
    f("Add audio", "File", "import sound music audio track add music", "Adds music or sound effects as audio tracks.", Run(C::ImportAudio)),
    f("Add main song", "File", "song main song replacement track", "Sets the main song that plays under the edit.", Run(C::AddSong)),
    f("Add image", "File", "image picture logo overlay png", "Adds an image overlay. Position and keyframe it on the Look page under Overlays.", Run(C::ImportImages)),
    f("Import lyrics (.srt)", "File", "srt subtitles import captions file", "Loads captions from an .srt file.", Run(C::ImportLyrics)),
    f("Save lyrics (.srt)", "File", "export srt subtitles captions file", "Writes the captions to an .srt file.", Run(C::ExportSrt)),
    f("Autosaves", "File", "recover recovery autosave crash backup", "Lists autosaved drafts you can reopen.", Run(C::Autosaves)),
    f("Medal clips", "File", "medal game recordings library clips browse", "Browses your Medal game recordings and imports a clip.", Run(C::Medal)),
    // Edit
    f("Undo", "Edit", "undo ctrl z revert back", "Restores the previous state (Ctrl+Z). Céline's approved edits undo the same way.", Run(C::Undo)),
    f("Redo", "Edit", "redo ctrl y", "Reapplies the last undone change (Ctrl+Y).", Run(C::Redo)),
    f("Split at playhead", "Edit", "split cut blade razor s", "Cuts the clip under the playhead in two (S).", Run(C::Split)),
    f("Select all lyrics", "Edit", "select all captions lines ctrl a", "Selects every caption line on the Lyrics page (Ctrl+A).", Run(C::SelectAllLyrics)),
    f("Preferences", "Edit", "settings options preferences ctrl comma", "Opens Preferences (Ctrl+,).", Run(C::Preferences)),
    f("Search actions", "Edit", "command palette ctrl k quick command", "Opens the action search (Ctrl+K).", Run(C::SearchActions)),
    // View
    f("Inspector", "View", "inspector side panel show hide", "Shows or hides the Inspector on the right.", Run(C::ToggleInspector)),
    f("Media pool", "View", "media pool bin thumbnails", "Shows or hides the Media Pool on the Edit page.", Run(C::ToggleMediaPool)),
    f("Focus viewer", "View", "focus preview distraction free alt p", "Gives the viewer the whole window (Alt+P).", Run(C::FocusViewer)),
    f("Fullscreen", "View", "fullscreen f11", "Toggles fullscreen (F11).", Run(C::Fullscreen)),
    f("Lite preview", "View", "lite preview faster slow pc", "Lower-cost preview for slower PCs. Export quality is not affected.", Run(C::LitePreview)),
    f("Ambient animation", "View", "ambient animation background", "Turns the ambient background animation on or off.", Run(C::AmbientMotion)),
    f("Reduce interface motion", "View", "reduce motion animations", "Turns interface animations off.", Run(C::ReduceMotion)),
    // Playback
    f("Play / pause", "Playback", "play pause space start stop playback", "Plays or pauses the timeline (Space).", Run(C::PlayPause)),
    f("Go to start", "Playback", "start beginning home", "Moves the playhead to the start (Home).", Run(C::GoStart)),
    f("Go to end", "Playback", "end finish", "Moves the playhead to the end (End).", Run(C::GoEnd)),
    f("Back 1 second", "Playback", "back rewind second", "Steps back one second (Shift+Left).", Run(C::Back1)),
    f("Forward 1 second", "Playback", "forward second skip", "Steps forward one second (Shift+Right).", Run(C::Forward1)),
    f("Previous frame", "Playback", "previous frame comma step", "Steps back one frame (,).", Run(C::PrevFrame)),
    f("Next frame", "Playback", "next frame period step", "Steps forward one frame (.).", Run(C::NextFrame)),
    // Workspace pages
    f("Media page", "Workspace", "media page project", "Project files, media and the Medal library.", Run(C::Page(I::Media))),
    f("Edit page", "Workspace", "edit page cut", "Viewer, Media Pool, Inspector and timeline for cutting.", Run(C::Page(I::Edit))),
    f("Audio page", "Workspace", "audio page mixer mix", "Music, sound tracks, volumes and ducking.", Run(C::Page(I::Audio))),
    f("Lyrics page", "Workspace", "lyrics page captions subtitles", "Generate, review and time captions.", Run(C::Page(I::Lyrics))),
    f("Look page", "Workspace", "look page style motion", "Caption style, motion, video effects and overlays.", Run(C::Page(I::Style))),
    f("Deliver page", "Workspace", "deliver page export render", "Export settings and the render queue.", Run(C::Page(I::Export))),
    // Timeline
    f("Fit timeline", "Timeline", "fit zoom whole timeline", "Zooms the timeline to show the whole edit.", Run(C::FitTimeline)),
    f("Zoom", "Timeline", "zoom timeline in out", "Use the Zoom slider in the timeline toolbar, or + / - / 0.", Open(I::Edit, "Zoom")),
    f("Snap", "Timeline", "snap snapping magnet", "Snaps clips and captions to edit points.", Run(C::ToggleSnap)),
    f("Follow playhead", "Timeline", "follow scroll playhead", "Keeps the playhead in view while playing.", Run(C::ToggleFollow)),
    f("Tracks", "Timeline", "tracks dialog layers lanes", "Opens the Tracks dialog to arrange video layers.", Run(C::Tracks)),
    f("Join next clip", "Timeline", "join merge clips heal", "Rejoins a split pair at the playhead.", Run(C::JoinClip)),
    f("Close video gaps", "Timeline", "gaps close ripple", "Closes empty gaps between video clips.", Ask("close gaps")),
    f("Cinematic bars", "Timeline", "letterbox cinematic bars black bars", "Adds animated letterbox bars. Edit them on the Look page under Overlays.", Run(C::AddCinemaBars)),
    f("Beats", "Timeline", "beats beat markers rhythm detect", "Detects beats in the music and shows markers on the timeline.", Open(I::Edit, "Beats")),
    f("Track size", "Timeline", "track height lane size", "Changes the video and audio lane heights.", Prefs("Timeline", "Video track height")),
    f("Show video track", "Tracks", "hide video track eye", "Shows or hides the video track.", Run(C::Track(0))),
    f("Mute video audio", "Tracks", "mute video sound game audio", "Mutes the sound of the video clips.", Run(C::Track(1))),
    f("Show audio track", "Tracks", "hide music track", "Shows or hides music and sound tracks.", Run(C::Track(2))),
    f("Mute music", "Tracks", "mute music audio tracks", "Mutes music and sound tracks.", Run(C::Track(3))),
    f("Show lyrics track", "Tracks", "hide captions track", "Shows or hides captions.", Run(C::Track(4))),
    f("Lock lyrics", "Tracks", "lock unlock captions", "Locks captions so they can't be edited by accident.", Run(C::Track(5))),
    f("Show overlays", "Tracks", "images overlays hide", "Shows or hides image overlays.", Run(C::Track(6))),
    f("Show adjustments", "Tracks", "adjustment layers hide", "Shows or hides timed adjustment layers.", Run(C::Track(7))),
    // Viewer
    f("Jump to timecode", "Viewer", "jump go to time timecode", "Click the timecode under the viewer and type a time. Or ask me: \"go to 1:23\".", Open(I::Edit, "Timeline Viewer")),
    f("Preview volume", "Viewer", "preview volume loudness", "Preview menu under the viewer: preview volume and scale.", Open(I::Edit, "Timeline Viewer")),
    f("Reset caption position", "Viewer", "reset caption position drag text", "Preview menu under the viewer resets dragged captions.", Open(I::Edit, "Timeline Viewer")),
    // Inspector · Edit (clip)
    f("Clip position", "Clip", "custom timeline position place layer track", "Places a clip freely on any video track.", Open(I::Edit, "Position")),
    f("Clip speed", "Clip", "speed slow fast clip speed", "Changes clip speed from 0.25× to 2×. Ask me: \"speed up clip 2 to 1.5×\".", Open(I::Edit, "Speed")),
    f("Clip fades", "Clip", "fade in fade out clip", "Fades a clip in or out. Ask me: \"fade in all clips 0.5 s\".", Open(I::Edit, "Fade")),
    f("Source range", "Clip", "in out trim source range", "Trims the clip's source in and out points.", Open(I::Edit, "Source range")),
    f("Timed speed", "Clip", "speed ramp timed speed ramping", "Speed ramps over a time range.", Open(I::Edit, "Timed speed")),
    f("Local slow motion", "Clip", "slow motion slowmo interpolation", "Slow motion over a range with frame blending.", Open(I::Edit, "Local slow motion")),
    f("Delete clip", "Clip", "delete remove clip", "Removes the selected clip. Ask me: \"delete clip 3\".", Ask("delete clip")),
    // Audio
    f("Track volume", "Audio", "volume loudness music volume level", "Sets the selected track's volume. Ask me: \"music to 40%\".", Open(I::Audio, "Music ducking")),
    f("Music ducking", "Audio", "duck ducking lower music under dialogue voice", "Lowers music automatically under dialogue. Ask me: \"lower the music under dialogue\".", Open(I::Audio, "Music ducking")),
    f("Project audio mix", "Audio", "mix gameplay audio stop at last item", "Mixing gameplay or interview sound with music, and where the edit ends.", Open(I::Audio, "Project audio mix")),
    // Lyrics
    f("Generate captions", "Lyrics", "transcribe generate captions subtitles whisper speech to text auto captions", "Transcribes speech with Whisper on this PC. Ask me: \"add captions\".", Open(I::Lyrics, "Generate from audio")),
    f("Correct lyric timing", "Lyrics", "timing sync offset shift captions", "Shifts or stretches caption timing.", Open(I::Lyrics, "Correct lyric timing")),
    f("Shading & foreground", "Lyrics", "behind subject depth shading", "Places captions behind the subject using the chroma key.", Open(I::Lyrics, "Shading & foreground")),
    f("Review lyrics", "Lyrics", "review confidence check captions", "Filter lines that need review on the Lyrics page.", Open(I::Lyrics, "Generate from audio")),
    // Look
    f("Caption style presets", "Look", "presets caption style templates", "One-click caption looks.", Open(I::Style, "Presets")),
    f("Font size", "Look", "font size caption size bigger smaller", "Caption size. Ask me: \"make captions bigger\".", Open(I::Style, "Font size")),
    f("Caption position & fade", "Look", "caption position fade placement", "Where captions sit and how they fade.", Open(I::Style, "Position & fade")),
    f("Caption background", "Look", "caption background card panel box", "Caption cards and panels.", Open(I::Style, "Background")),
    f("Outline", "Look", "outline stroke caption border", "Caption outline width and color.", Open(I::Style, "Outline width")),
    f("Shadow", "Look", "shadow drop shadow", "Caption shadow size.", Open(I::Style, "Shadow size")),
    f("Timed lyrics", "Look", "timed lyric looks per line", "Per-line looks over time.", Open(I::Style, "Timed lyrics")),
    f("Customize this line", "Look", "single line style override", "Styles one selected line differently.", Open(I::Style, "Customize this line")),
    f("Lyric motion", "Look", "animation keyframes motion caption animation", "Caption animation and keyframes.", Open(I::Animate, "Project lyric animation")),
    f("Color grade", "Look", "saturation contrast brightness grade color black and white", "Grade sliders on the Video tab. Ask me: \"black and white\" or \"more contrast\".", Open(I::VideoFx, "Saturation")),
    f("Film effects", "Look", "vignette grain sharpen film", "Vignette, grain, sharpen, RGB split.", Open(I::VideoFx, "Vignette")),
    f("Frame zoom & rotation", "Look", "zoom reframe crop rotate flip", "Zooms, rotates or flips the frame. Ask me: \"reframe for vertical\".", Open(I::VideoFx, "Zoom")),
    f("Stylize effects", "Look", "posterize pixelate shake flicker duotone", "Stylized looks: posterize, pixelate, shake.", Open(I::VideoFx, "Posterize")),
    f("Timed adjustments", "Look", "adjustment layer timed effect", "Effects for part of the timeline.", Open(I::VideoFx, "Timed adjustments")),
    f("Motion blur", "Look", "motion blur shutter", "Shared-renderer motion blur.", Open(I::VideoFx, "Motion blur")),
    f("Chroma key", "Look", "green screen chroma key keyer remove background", "Removes a green or blue screen. Pick the key color, then refine with Choke and Feather.", Open(I::VideoFx, "Chroma Key")),
    f("Gameplay mask", "Look", "gameplay mask foreground analysis moving character first person hands", "Select a gameplay clip in the key and matte controls, then analyze its foreground on this PC.", Open(I::VideoFx, "Chroma Key")),
    f("Image overlays", "Look", "overlay image logo keyframes", "Position, size, fade and keyframes for images.", Open(I::Image, "Image keyframes")),
    f("Cinematic bars settings", "Look", "letterbox bars settings", "Bar height and enter/exit animation.", Open(I::Image, "Cinematic bars")),
    // Deliver
    f("Export video", "Deliver", "export render mp4 deliver save video", "Choose a preset and file on the Deliver page, then Export. I'll open it for you.", Open(I::Export, "Output")),
    f("Export presets", "Deliver", "portrait 9:16 square 1:1 4:5 720p 1080p preset", "Output sizes on the Deliver page. Ask me: \"make it vertical\".", Open(I::Export, "Output")),
    f("Hardware encoder", "Deliver", "nvidia nvenc amd amf intel quick sync qsv gpu encoder", "Tries NVIDIA NVENC, AMD AMF and Intel Quick Sync, then falls back to CPU.", Prefs("Saving & export", "Encoder")),
    f("Render queue", "Deliver", "queue render jobs cancel retry", "Queued, running and finished exports.", Open(I::Export, "Output")),
    // Preferences
    f("Interface scale", "Preferences", "ui scale size zoom interface", "Makes the whole interface bigger or smaller.", Prefs("Interface", "Interface scale")),
    f("Accent colour", "Preferences", "accent color colour theme highlight", "The highlight color.", Prefs("Interface", "Accent colour")),
    f("Open on page", "Preferences", "start page startup page", "The page the app opens on.", Prefs("Interface", "Open on page")),
    f("Preview audio", "Preferences", "start muted preview audio", "Starts with preview audio muted.", Prefs("Playback", "Preview audio")),
    f("Arrow-key step", "Preferences", "arrow key step seek", "How far the arrow keys move the playhead.", Prefs("Playback", "Arrow-key step")),
    f("Default Whisper model", "Preferences", "whisper model transcription model", "Model used for captions.", Prefs("Lyrics", "Default model")),
    f("Caption language", "Preferences", "language transcription language", "Language for captions, or auto.", Prefs("Lyrics", "Language")),
    f("Caption length", "Preferences", "caption length impact word line", "Impact phrases, single words or full lines.", Prefs("Lyrics", "Caption length")),
    f("Autosave interval", "Preferences", "autosave interval minutes", "How often drafts autosave.", Prefs("Saving & export", "Autosave every")),
    f("AI model for Céline", "Preferences", "ai model own ai ollama gguf server api", "Which AI Céline uses for open-ended requests: built-in, your own model file, or your own server.", Prefs("AI assistant", "Envy uses")),
    // Edit-style research effects
    f("Grade looks", "Look", "look grade 4k contrast purple neon teal orange red black color pop isolation", "One-click grades: 4K contrast, Purple neon, Teal & orange, Red & black, Color pop. Ask me: \"give it a teal and orange look\".", Open(I::VideoFx, "Looks")),
    f("Neon edges", "Look", "neon edges outline glow edges trace", "Traces edges and makes them glow (wide, medium and core), with rainbow and beat pulse options.", Open(I::VideoFx, "Neon edges")),
    f("Impacts", "Look", "impact flash zoom punch shake hit", "Impact hit, flash, zoom punch and shake at the playhead or on every beat. Ask me: \"add a zoom punch on the beat\".", Open(I::VideoFx, "Impacts")),
    f("Velocity ramp", "Clip", "velocity speed ramp fast slow", "Fast in, slow motion on the hit, fast out. Ask me: \"velocity ramp at 0:12\".", Open(I::Edit, "Velocity ramp at playhead")),
    f("Beat-synced cuts", "Timeline", "beat sync cut on the beat snap cuts", "Cuts on every beat or every 2 beats, or snaps existing cuts to the beat. Ask me: \"cut to the beat\".", Open(I::Edit, "Beats")),
    f("Text effects", "Look", "text effects karaoke glitch chrome gradient typewriter word pop blur in neon text 3d video in text scanlines wave", "Stackable text effects with presets and sliders. Ask me: \"make the captions karaoke\" or \"glitch the text\".", Open(I::Style, "Text effects")),
    // Céline workflows
    f("Make a promo", "Céline", "promo highlight teaser trailer reel short clip vertical promo", "Ask: \"Make a 30-second vertical promo from this interview. Open with the strongest quote, add captions, and lower the music under dialogue.\"", Ask("promo")),
    f("Find a spoken moment", "Céline", "find search where say said mention talk", "Ask: \"find where they talk about the launch\". I search the transcript and jump there.", Ask("find")),
    f("Remove a range", "Céline", "cut remove range trim section ripple delete", "Ask: \"cut 00:08.2–00:11.4\". The timeline closes up and captions follow.", Ask("cut range")),
    f("Remove filler words", "Céline", "filler um uh ums", "Ask: \"remove filler words\".", Ask("filler")),
    f("Vertical format", "Céline", "vertical portrait 9:16 tiktok reels shorts square landscape", "Ask: \"make it vertical\". I set 1080×1920 and reframe the shot.", Ask("vertical")),
    f("Keyboard shortcuts", "Help", "shortcuts keys hotkeys keyboard", "Lists every key command (?).", Run(C::Shortcuts)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Workspace,
    Header,
    Composer,
    Pages,
    Timeline,
    Viewer,
    Inspector,
    Preferences,
    AiSettings,
    File,
    Tools,
    Media,
    ActionSearch,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Page { Media, Edit, Audio, Lyrics, Look, Deliver }

/// Navigation and visible labels for read-only guidance in Studio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Spotlight {
    pub area: Area,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<Page>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<&'static str>,
    pub control: &'static str,
}

impl Spotlight {
    fn new(area: Area, page: Option<Page>, control: &'static str) -> Self {
        Self { area, page, section: None, group: None, control }
    }

    fn section(mut self, section: &'static str) -> Self {
        self.section = Some(section);
        self
    }

    fn group(mut self, group: &'static str) -> Self {
        self.group = Some(group);
        self
    }
}

fn workspace(page: Page, control: &'static str) -> Spotlight {
    Spotlight::new(Area::Workspace, Some(page), control)
}

fn look(section: &'static str, group: Option<&'static str>, control: &'static str) -> Spotlight {
    let spot = workspace(Page::Look, control).section(section);
    match group {
        Some(group) => spot.group(group),
        None => spot,
    }
}

fn preferences(section: &'static str, control: &'static str) -> Spotlight {
    Spotlight::new(Area::Preferences, None, control).section(section)
}

impl Feature {
    pub fn studio_spotlight(&self) -> Option<Spotlight> {
        use Area::*;
        use Page::*;

        let spot = match self.how {
            Run(C::NewProject) => Spotlight::new(File, None, "New project"),
            Run(C::OpenProject | C::ImportLegacy) => Spotlight::new(File, None, "Open…"),
            Run(C::Save) => Spotlight::new(File, None, "Save"),
            Run(C::SaveAs) => Spotlight::new(File, None, "Save as…"),
            Run(C::ImportMedia) => Spotlight::new(File, None, "Import media…"),
            Run(C::ImportAudio) => workspace(Audio, "Import audio…"),
            Run(C::AddSong) => workspace(Audio, "Add main song…"),
            Run(C::ImportImages) => look("Overlays & key", Some("Image overlays"), "Add image…"),
            Run(C::ImportLyrics) => Spotlight::new(File, None, "Import lyrics (.srt)…"),
            Run(C::ExportSrt) => Spotlight::new(File, None, "Save lyrics (.srt)…"),
            Run(C::Autosaves) => Spotlight::new(File, None, "Autosaves"),
            Run(C::Medal) => Spotlight::new(Area::Media, Some(Page::Media), "Medal"),
            Run(C::Undo) => Spotlight::new(Header, None, "Undo"),
            Run(C::Redo) => Spotlight::new(Header, None, "Redo"),
            Run(C::Split) => Spotlight::new(ActionSearch, None, "Split at playhead"),
            Run(C::SelectAllLyrics) => workspace(Lyrics, "Select visible"),
            Run(C::Preferences) => Spotlight::new(Preferences, None, "Preferences"),
            Run(C::SearchActions) => Spotlight::new(ActionSearch, None, "Search actions"),
            Run(C::ToggleInspector) => Spotlight::new(Header, Some(Edit), "Inspector"),
            Run(C::ToggleMediaPool) => preferences("Interface", "Show media pool on the Edit page"),
            Run(C::FocusViewer) => Spotlight::new(ActionSearch, None, "Focus viewer"),
            Run(C::Fullscreen) => Spotlight::new(ActionSearch, None, "Fullscreen"),
            Run(C::LitePreview) => preferences("Playback", "Lite preview"),
            Run(C::AmbientMotion) => preferences("Interface", "Ambient background animation"),
            Run(C::ReduceMotion) => preferences("Interface", "Reduce interface motion"),
            Run(C::PlayPause) => Spotlight::new(Viewer, Some(Edit), "Play"),
            Run(C::GoStart) => Spotlight::new(ActionSearch, None, "Go to start"),
            Run(C::GoEnd) => Spotlight::new(ActionSearch, None, "Go to end"),
            Run(C::Back1) => Spotlight::new(Viewer, Some(Edit), "Back one second"),
            Run(C::Forward1) => Spotlight::new(Viewer, Some(Edit), "Forward one second"),
            Run(C::PrevFrame | C::NextFrame) => Spotlight::new(Viewer, Some(Edit), "Playhead timecode"),
            Run(C::Page(panel)) => {
                let (page, label) = match panel {
                    Panel::Media => (Page::Media, "Media"),
                    Panel::Edit => (Edit, "Edit"),
                    Panel::Audio => (Audio, "Audio"),
                    Panel::Lyrics => (Lyrics, "Lyrics"),
                    Panel::Export => (Deliver, "Deliver"),
                    _ => (Look, "Look"),
                };
                Spotlight::new(Pages, Some(page), label)
            }
            Run(C::Deliver | C::ExportNow) => workspace(Deliver, "Add to render queue…"),
            Run(C::FitTimeline) => Spotlight::new(ActionSearch, Some(Edit), "Fit timeline"),
            Run(C::ToggleFollow) => Spotlight::new(Timeline, Some(Edit), "Follow"),
            Run(C::ToggleSnap) => Spotlight::new(Timeline, Some(Edit), "Snap"),
            Run(C::Tracks) => Spotlight::new(Tools, Some(Edit), "Track settings"),
            Run(C::JoinClip) => Spotlight::new(Tools, Some(Edit), "Join with the next clip"),
            Run(C::CloseGaps) | Ask("close gaps") => Spotlight::new(Tools, Some(Edit), "Close gaps"),
            Run(C::AddCinemaBars) => Spotlight::new(Tools, Some(Edit), "Add cinematic bars"),
            Run(C::Track(track)) => Spotlight::new(Tools, Some(Edit), match track {
                0 => "Show video",
                1 => "Mute video",
                2 => "Show audio",
                3 => "Mute audio",
                4 => "Show captions",
                5 => "Lock captions",
                6 => "Show images",
                _ => return Some(look("Picture", Some("Timed effects"), "Show adjustment layers")),
            }),
            Run(C::Shortcuts) => Spotlight::new(Help, None, "Keyboard shortcuts"),
            Open(I::Edit, "Position") => Spotlight::new(Inspector, Some(Edit), "Timeline start"),
            Open(I::Edit, "Source range") => Spotlight::new(Inspector, Some(Edit), "Source in"),
            Open(I::Edit, "Timed speed") => Spotlight::new(Inspector, Some(Edit), "Timed speed"),
            Open(I::Edit, "Local slow motion") => Spotlight::new(Inspector, Some(Edit), "Add range at playhead").section("Timed speed"),
            Open(I::Edit, "Velocity ramp at playhead") => Spotlight::new(Inspector, Some(Edit), "Velocity ramp at playhead").section("Timed speed"),
            Open(I::Edit, "Zoom") => Spotlight::new(Timeline, Some(Edit), "Timeline"),
            Open(I::Edit, "Beats") if self.name == "Beat-synced cuts" =>
                Spotlight::new(Tools, Some(Edit), "Cut on every beat"),
            Open(I::Edit, "Beats") => workspace(Audio, "Detect beats"),
            Open(I::Edit, "Timeline Viewer") if self.name == "Reset caption position" =>
                Spotlight::new(ActionSearch, Some(Edit), "Reset caption position"),
            Open(I::Edit, "Timeline Viewer") => Spotlight::new(Viewer, Some(Edit), match self.name {
                "Preview volume" => "Preview settings",
                _ => "Playhead timecode",
            }),
            Open(I::Edit, "Fade") => Spotlight::new(Inspector, Some(Edit), "Fade in"),
            Open(I::Edit, control) => Spotlight::new(Inspector, Some(Edit), control),
            Open(I::Audio, _) if self.name == "Track volume" => workspace(Audio, "Volume"),
            Open(I::Audio, control) => workspace(Audio, control),
            Open(I::Lyrics, "Generate from audio") if self.name == "Review lyrics" => workspace(Lyrics, "Filter"),
            Open(I::Lyrics, "Generate from audio") => workspace(Lyrics, "Generate with Whisper"),
            Open(I::Lyrics, "Correct lyric timing") => workspace(Lyrics, "Shift (s)").section("Timing & looks"),
            Open(I::Lyrics, "Shading & foreground") => look("Text", Some("Shading & foreground"), "Shading & foreground"),
            Open(I::Style, "Presets") => look("Text", None, "Caption presets"),
            Open(I::Style, "Font size") => look("Text", Some("Typography"), "Font size"),
            Open(I::Style, "Position & fade") => look("Text", Some("Layout & position"), "Layout & position"),
            Open(I::Style, "Background") => look("Text", Some("Background"), "Background"),
            Open(I::Style, "Outline width") => look("Text", Some("Shading & foreground"), "Outline"),
            Open(I::Style, "Shadow size") => look("Text", Some("Shading & foreground"), "Shadow"),
            Open(I::Style, "Timed lyrics") => look("Text", None, "Timed lyrics"),
            Open(I::Style, "Customize this line") => look("Text", Some("Timed lyrics"), "Customize this line"),
            Open(I::Style, "Text effects") => look("Text", Some("Text effects"), "Text effects"),
            Open(I::Animate, _) => look("Text", Some("Animation"), "Animation"),
            Open(I::VideoFx, "Looks") => look("Picture", Some("Grade"), "Picture looks"),
            Open(I::VideoFx, "Saturation") => look("Picture", Some("Grade"), "Saturation"),
            Open(I::VideoFx, "Vignette") => look("Picture", Some("Film"), "Vignette"),
            Open(I::VideoFx, "Zoom") => look("Picture", Some("Frame"), "Zoom"),
            Open(I::VideoFx, "Posterize") => look("Picture", Some("Stylize"), "Posterize"),
            Open(I::VideoFx, "Timed adjustments") => look("Picture", Some("Timed effects"), "Adjustment layers"),
            Open(I::VideoFx, "Impacts") => look("Picture", Some("Timed effects"), "Impacts"),
            Open(I::VideoFx, "Motion blur") => look("Picture", Some("Motion blur"), "Motion blur"),
            Open(I::VideoFx, "Chroma Key") if self.name == "Gameplay mask" =>
                look("Overlays & key", Some("Chroma key & matte"), "Gameplay mask"),
            Open(I::VideoFx, "Chroma Key") => look("Overlays & key", None, "Chroma key & matte"),
            Open(I::VideoFx, "Neon edges") => look("Picture", Some("Neon edges"), "Neon edges"),
            Open(I::Image, "Image keyframes") => look("Overlays & key", None, "Image overlays"),
            Open(I::Image, control) => look("Overlays & key", None, control),
            Open(I::Export, _) => workspace(Deliver, match self.name {
                "Export video" => "Add to render queue…",
                "Render queue" => "Render queue",
                "Export presets" => "Output sizes",
                _ => "Output",
            }),
            Prefs("AI assistant", _) => Spotlight::new(AiSettings, None, "Model"),
            Prefs("Saving & export", "Encoder") =>
                preferences("Saving & export", "Use hardware encoding when available"),
            Prefs("Playback", "Preview audio") =>
                preferences("Playback", "Start with preview audio muted"),
            Prefs("Lyrics", "Default model") => preferences("Captions (Whisper)", "Model"),
            Prefs("Lyrics", "Caption length") => preferences("Captions (Whisper)", "Caption style"),
            Prefs("Lyrics", control) => preferences("Captions (Whisper)", control),
            Prefs(section, control) => preferences(section, control),
            Ask("delete clip") => Spotlight::new(Timeline, Some(Edit), "Delete"),
            Ask("vertical") => workspace(Deliver, "Portrait 9:16"),
            Open(panel, control) => match panel {
                I::Lyrics => workspace(Lyrics, control),
                I::Style => look("Text", None, control),
                I::VideoFx => look("Picture", None, control),
                _ => return None,
            },
            Ask(_) => Spotlight::new(Composer, None, "Ask Céline"),
        };
        Some(spot)
    }

    /// Classic text is shared in full. Studio-specific interaction details
    /// override descriptions that refer to a different control or shortcut.
    pub fn studio_help(&self) -> &'static str {
        match self.name {
            "Zoom" => "Hold Ctrl and scroll over the timeline to zoom around the pointer. Press 0 to fit the whole project.",
            "Fit timeline" => "Press 0 or choose Fit timeline in action search to see the whole project.",
            "Tracks" => "Open Track settings in Tools to adjust visibility, mute, lyric locking and track heights. Apply saves your changes.",
            "Select all lyrics" => "Press Ctrl+A on Edit to select every cue. On Lyrics, Ctrl+A selects the visible lines.",
            "Correct lyric timing" => "Open Timing & looks in Lyrics to shift or stretch selected lines or align their active start to the playhead.",
            "Jump to timecode" => "Type a time in the viewer timecode and press Enter. You can also ask me to go to a time.",
            "Preview volume" => "Open Preview settings beside Sound to adjust preview volume or scale.",
            "Reset caption position" => "Choose Reset caption position in action search to restore the placement of all captions. For one caption, right-click it in the viewer.",
            "Autosaves" => "Choose Autosaves in File to reopen, rename or remove a recovery draft.",
            "Add main song" => "In Audio, choose Add main song or Replace main song if one is already set.",
            "Track volume" => "Select a track in Audio to adjust its volume. The main song has its own Song volume control.",
            "Preview audio" => "The Preview audio setting applies when Studio starts. Use the speaker button to change it during the current session.",
            "Keyboard shortcuts" => "Press ? to open the keyboard reference.",
            "Generate captions" => "Open Generate with Whisper on the Lyrics page. Select your audio source, transcribe, then review and apply the result.",
            "Close video gaps" => "Choose Close gaps in Tools to close empty gaps between video clips.",
            _ => self.help,
        }
    }
}

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

pub fn general_help(text: &str) -> bool {
    let text = tokens(text).join(" ");
    matches!(text.as_str(), "help" | "tools" | "feature list" | "what can you do" | "what do you do")
        || ["what can you do", "what are you able", "list your tools", "what are your tools"]
            .iter().any(|phrase| text.contains(phrase))
}

pub fn wants_guidance(text: &str) -> bool {
    let text = tokens(text).join(" ");
    [
        "show me where", "show me how", "where is", "where are", "where do i", "where can i",
        "where can i find", "how do i", "how can i", "how to", "what does", "what is",
        "explain", "help with", "help me with",
    ].iter().any(|phrase| text.starts_with(phrase) || text.contains(&format!(" {phrase}")))
}

/// Match complete feature names first, then Classic's alias words.
pub fn find(text: &str) -> Option<&'static Feature> {
    const STOP: &[&str] = &[
        "the", "a", "an", "to", "my", "in", "on", "of", "and", "how", "do", "i", "is", "it",
        "what", "where", "can", "you", "me", "this", "that", "for", "with", "use", "does",
        "open", "show", "turn", "set", "please", "find", "studio", "celine", "céline", "about",
        "help", "explain", "tell", "control", "button", "slider",
    ];
    let request = tokens(text);
    let normalized = format!(" {} ", request.join(" "));
    let words: std::collections::HashSet<_> = request.iter().map(String::as_str)
        .filter(|word| word.len() > 1 && !STOP.contains(word)).collect();
    FEATURES.iter().enumerate().filter_map(|(index, feature)| {
        let name = tokens(feature.name);
        let name_phrase = format!(" {} ", name.join(" "));
        if normalized.contains(&name_phrase) {
            return Some(((2, name_phrase.len(), usize::MAX - index), feature));
        }
        let aliases = tokens(feature.words);
        let overlap = words.iter().map(|word| {
            if name.iter().any(|known| known == word) { 2 }
            else if aliases.iter().any(|known| known == word || (word.len() > 4 && known.starts_with(word))) { 1 }
            else { 0 }
        }).sum::<usize>();
        (overlap > 0).then_some(((1, overlap, usize::MAX - index), feature))
    }).max_by_key(|(score, _)| *score).map(|(_, feature)| feature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_classic_feature_keeps_its_exact_name_and_discovery() {
        assert_eq!(FEATURES.len(), 119);
        for feature in FEATURES {
            assert_eq!(find(&format!("How do I use {}?", feature.name)).unwrap().name, feature.name);
            assert_eq!(find(&format!("Show me where {} is", feature.name)).unwrap().name, feature.name);
            assert!(feature.studio_spotlight().is_some(), "No control for {}", feature.name);
        }
    }

    #[test]
    fn guidance_resolves_aliases_to_current_studio_controls() {
        for (prompt, wanted, page, section, group, control) in [
            ("Show me where to correct lyric timing", "Correct lyric timing", Some(Page::Lyrics), Some("Timing & looks"), None, "Shift (s)"),
            ("Show me where to follow playhead", "Follow playhead", Some(Page::Edit), None, None, "Follow"),
            ("Show me where to select all lyrics", "Select all lyrics", Some(Page::Lyrics), None, None, "Select visible"),
            ("Show me where the green screen keyer is", "Chroma key", Some(Page::Look), Some("Overlays & key"), None, "Chroma key & matte"),
            ("Show me where the gameplay mask is", "Gameplay mask", Some(Page::Look), Some("Overlays & key"), Some("Chroma key & matte"), "Gameplay mask"),
            ("Where can I find the glow edges?", "Neon edges", Some(Page::Look), Some("Picture"), Some("Neon edges"), "Neon edges"),
            ("How do I find the render queue?", "Render queue", Some(Page::Deliver), None, None, "Render queue"),
            ("Show me where to change the arrow-key step", "Arrow-key step", None, Some("Playback"), None, "Arrow-key step"),
        ] {
            assert!(wants_guidance(prompt), "{prompt}");
            let feature = find(prompt).unwrap();
            assert_eq!(feature.name, wanted);
            let spot = feature.studio_spotlight().unwrap();
            assert_eq!((spot.page, spot.section, spot.group, spot.control), (page, section, group, control));
        }
        assert!(!wants_guidance("Could you add cinematic bars?"));
        assert!(!wants_guidance("Find where they talk about the launch"));
    }
}
