//! A reusable source decoder for short, unfinished viewer requests on Windows.
use image::{codecs::jpeg::JpegEncoder, ExtendedColorType};
use sl_envy_engine::{model::Project, preview::native_draft_source, source_preview::{MediaFoundation, SourceReader}};
use std::{path::PathBuf, time::SystemTime};

#[derive(PartialEq)]
struct Source {
    path: PathBuf,
    size: [usize; 2],
    modified: SystemTime,
    bytes: u64,
}

#[derive(Default)]
pub struct NativeDraft {
    // Drop samples before shutting down Media Foundation on this worker.
    reader: Option<(Source, Option<SourceReader>)>,
    platform: Option<Option<MediaFoundation>>,
}

fn fit([width, height]: [usize; 2], [out_w, out_h]: [usize; 2]) -> [usize; 2] {
    if width * out_h >= height * out_w {
        [out_w, ((height * out_w + width / 2) / width).max(1)]
    } else {
        [((width * out_h + height / 2) / height).max(1), out_h]
    }
}

fn letterbox(pixels: Vec<[u8; 3]>, content: [usize; 2], output: [usize; 2]) -> Vec<[u8; 3]> {
    if content == output { return pixels; }
    let [width, height] = content;
    let [out_w, out_h] = output;
    let (left, top) = ((out_w - width) / 2, (out_h - height) / 2);
    let mut framed = vec![[0; 3]; out_w * out_h];
    for (y, row) in pixels.chunks_exact(width).enumerate() {
        let start = (top + y) * out_w + left;
        framed[start..start + width].copy_from_slice(row);
    }
    framed
}

// A settled still can use a decoded sample only if the exact output tick
// is a clean, unambiguous frame on the source grid. Composites stay on FFmpeg.
fn clean_tick(p:&Project, at:f64) -> Option<f64> {
    if !p.fps.is_finite() || !(1.0..=240.0).contains(&p.fps) { return None; }
    // On high-rate projects opening MF for the poster immediately before
    // WebView2 starts its own decoder caused a repeatable burst of drops.
    // Render the opening picture through the normal graph, which also warms
    // the caption renderer. Subsequent seeks can use the source reader.
    if p.fps > 60.0 && at < 1.0/p.fps { return None; }
    let tick=((at*p.fps-0.0001).ceil()/p.fps).max(0.0);
    let (a,_)=native_draft_source(p,at)?;
    let (c,t)=native_draft_source(p,tick)?;
    if !std::ptr::eq(a,c) || c.speed!=1.0 || c.fade_in!=0.0 || c.fade_out!=0.0
        || (p.fps-c.fps).abs()>0.001 || !c.fps.is_finite()
        || (t*c.fps-(t*c.fps).round()).abs()>0.001
        || p.clip_starts().zip(&p.clips).filter(|(start,clip)| *start<=tick && tick<*start+clip.duration()).count()!=1
    {return None;}
    Some(tick)
}

impl NativeDraft {
    pub fn jpeg(&mut self, project: &Project, at: f64, width: u32, height: u32, draft_request: bool,
                cancelled: impl Fn() -> bool) -> Option<Vec<u8>> {
        if !project.frame.is_default() { return None; }
        let at=if draft_request {at} else {clean_tick(project, at)?};
        let (clip, source_time) = native_draft_source(project, at)?;
        if cancelled() || width.max(height) > 2560 || width.min(height) > 1440 || clip.width > 16384 || clip.height > 16384 { return None; }
        let metadata = std::fs::metadata(&clip.path).ok()?;
        let size = [clip.width as usize, clip.height as usize];
        let output = [width as usize, height as usize];
        let content = fit(size, output);
        let platform = self.platform.get_or_insert_with(MediaFoundation::init).as_ref()?;
        let source = Source { path: clip.path.clone(), size, modified: metadata.modified().ok()?, bytes: metadata.len() };
        if self.reader.as_ref().is_none_or(|(key, _)| *key != source) {
            let reader = SourceReader::open_draft(platform, &source.path, size, content).ok();
            self.reader = Some((source, reader));
        }
        let (_, reader) = self.reader.as_mut()?;
        let rgb = |r, g, b| [r, g, b];
        let draft = reader.as_mut()?;
        let mut frame = draft.supports_size(content).then(|| draft.timed_frame(source_time, content, &cancelled, rgb)).flatten();
        if frame.is_none() && draft.uses_nv12() && !cancelled() {
            *reader = SourceReader::open(platform, &clip.path, size).ok();
            frame = reader.as_mut()?.timed_frame(source_time, content, &cancelled, rgb);
        }
        let (stamp, pixels) = frame?;
        if cancelled() || stamp + 0.000_001 < clip.source_start || stamp >= clip.source_end { return None; }
        if !draft_request && (stamp-source_time).abs()>0.0005 { return None; }
        let pixels = letterbox(pixels, content, output);
        if draft_request {
            if let Some(bytes)=scrub_jpeg(pixels.as_flattened(),width,height){return Some(bytes);}
        }
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, if draft_request {92} else {97})
            .encode(pixels.as_flattened(), width, height, ExtendedColorType::Rgb8).ok()?;
        Some(jpeg)
    }
}

// Runtime SIMD dispatch on supported CPUs. Keep 4:4:4 for colored text and HUDs.
fn scrub_jpeg(rgb:&[u8],width:u32,height:u32)->Option<Vec<u8>>{
    let mut bytes=Vec::with_capacity(rgb.len()/8);
    let mut encoder=jpeg_encoder::Encoder::new(&mut bytes,92);
    encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    encoder.encode(rgb,width.try_into().ok()?,height.try_into().ok()?,jpeg_encoder::ColorType::Rgb).ok()?;
    Some(bytes)
}

#[test]
fn scrub_jpeg_preserves_fine_color_and_odd_dimensions(){
    let pixels:Vec<u8>=(0..33*17).flat_map(|i|if i%2==0{[230u8,12,48]}else{[13,60,244]}).collect();
    let bytes=scrub_jpeg(&pixels,33,17).unwrap();
    let decoded=image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(decoded.dimensions(),(33,17));
    let errors:u32=decoded.as_raw().iter().zip(&pixels).map(|(a,b)|u32::from(a.abs_diff(*b))).sum();
    assert!(errors<6*pixels.len() as u32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_stills_require_the_correct_tick_and_no_composite() {
        let mut p:Project=serde_json::from_value(serde_json::json!({
            "fps":24,"export_width":1280,"export_height":720,
            "clips":[{"path":"source.mp4","name":"A","source_start":0,"source_end":5,"width":1280,"height":720,"fps":24,"has_audio":false}],
            "lyrics":[{"start":1,"end":2,"text":"Visible"}]
        })).unwrap();
        assert_eq!(clean_tick(&p,0.125),Some(0.125));
        assert_eq!(clean_tick(&p,0.126),Some(4.0/24.0));
        for at in [0.975,1.5,4.999] {assert!(clean_tick(&p,at).is_none());}
        p.clips[0].fps=120.0;
        p.fps=120.0;
        assert!(clean_tick(&p,0.0).is_none());
        assert_eq!(clean_tick(&p,0.125),Some(0.125));
        p.clips[0].speed=2.0;
        assert!(clean_tick(&p,0.125).is_none());
        p.clips[0].speed=1.0;
        p.clips.push(p.clips[0].clone());
        p.clips[1].timeline_start=Some(0.0);
        assert!(clean_tick(&p,0.125).is_none());
    }

    #[test]
    fn draft_letterbox_centers_portrait_and_landscape_sources() {
        assert_eq!(fit([1080, 1920], [640, 360]), [203, 360]);
        assert_eq!(fit([1920, 1080], [360, 640]), [360, 203]);
        let marker = [20, 40, 80];
        let framed = letterbox(vec![marker; 4], [2, 2], [4, 2]);
        assert_eq!(framed, [[0; 3], marker, marker, [0; 3], [0; 3], marker, marker, [0; 3]]);
    }
}
