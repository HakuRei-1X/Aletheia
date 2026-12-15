use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoEffects {
    #[serde(rename = "vblur")]
    pub blur: f64,
    #[serde(rename = "sat")]
    pub saturation: f64,
    #[serde(rename = "boost")]
    pub vibrance: f64,
    #[serde(rename = "bright")]
    pub brightness: f64,
    #[serde(rename = "contrast")]
    pub contrast: f64,
    #[serde(rename = "cTemp")]
    pub temperature: f64,
    #[serde(rename = "cTint")]
    pub tint: f64,
    #[serde(rename = "cHue")]
    pub hue: f64,
    #[serde(rename = "cGamma")]
    pub gamma: f64,
    #[serde(rename = "cGray")]
    pub grayscale: f64,
    #[serde(rename = "cSepia")]
    pub sepia: f64,
    #[serde(rename = "cInvert")]
    pub invert: f64,
    #[serde(rename = "vig")]
    pub vignette: f64,
    #[serde(rename = "grain")]
    pub grain: f64,
    #[serde(rename = "sharp")]
    pub sharpen: f64,
    #[serde(rename = "rgbs")]
    pub rgb_split: f64,
    #[serde(rename = "tZoom")]
    pub zoom: f64,
    #[serde(rename = "tRot")]
    pub rotation: f64,
    #[serde(rename = "tFill")]
    pub fill_corners: bool,
    #[serde(rename = "tFlipH")]
    pub flip_horizontally: bool,
    #[serde(rename = "tFlipV")]
    pub flip_vertically: bool,
    #[serde(rename = "post")]
    pub posterize: f64,
    #[serde(rename = "duoOn")]
    pub duotone: bool,
    #[serde(rename = "duoDark")]
    pub shadows: String,
    #[serde(rename = "duoLight")]
    pub highlights: String,
    #[serde(rename = "pix")]
    pub pixelate: f64,
    #[serde(rename = "edge")]
    pub edge_outline: bool,
    #[serde(rename = "flick")]
    pub flicker: f64,
    #[serde(rename = "shake")]
    pub shake: f64,
    #[serde(rename = "shakeSpd")]
    pub shake_speed: f64,
    /// Neon edges (the "Edge outline" switch): glow color, glow strength,
    /// edge detail, how far the picture darkens, rainbow cycling and a
    /// glow pulse on the music's beat.
    pub neon_color: String,
    pub neon_glow: f64,
    pub neon_detail: f64,
    pub neon_dim: f64,
    pub neon_rainbow: bool,
    pub neon_pulse: f64,
    /// Teal shadows and orange highlights, 0 to 100.
    pub split_tone: f64,
    /// Color isolation: keep one color, everything else gray.
    pub isolate: bool,
    pub isolate_color: String,
    pub isolate_range: f64,
    /// Added looks: directional blur, tilt-shift, matte fade, S-curve,
    /// glow, VHS, mirror, sketch, echo trails and auto enhance.
    pub dir_blur: f64,
    pub dir_blur_angle: f64,
    pub tilt_shift: f64,
    pub fade: f64,
    pub s_curve: f64,
    pub glow: f64,
    pub vhs: f64,
    pub mirror_h: bool,
    pub mirror_v: bool,
    pub sketch: f64,
    pub echo: f64,
    pub auto_enhance: bool,
    /// Wishlist effects: film halation, warm drifting light leak, CRT scanlines,
    /// barrel/pincushion lens bulge and radial zoom blur.
    pub halation: f64,
    pub light_leak: f64,
    pub crt_scanlines: f64,
    pub bulge: f64,
    pub zoom_blur: f64,
}

/// One-click grades from the edit research. Each sets ordinary sliders, so
/// the result stays editable.
pub const LOOKS: [&str; 6] = ["4K contrast", "Purple neon", "Teal & orange", "Red & black", "Color pop", "Clean"];

impl Default for VideoEffects {
    fn default() -> Self {
        Self {
            blur: 0.0,
            saturation: 100.0,
            vibrance: 0.0,
            brightness: 0.0,
            contrast: 100.0,
            temperature: 0.0,
            tint: 0.0,
            hue: 0.0,
            gamma: 100.0,
            grayscale: 0.0,
            sepia: 0.0,
            invert: 0.0,
            vignette: 0.0,
            grain: 0.0,
            sharpen: 0.0,
            rgb_split: 0.0,
            zoom: 100.0,
            rotation: 0.0,
            fill_corners: true,
            flip_horizontally: false,
            flip_vertically: false,
            posterize: 0.0,
            duotone: false,
            shadows: "#1a0b3d".into(),
            highlights: "#f0abfc".into(),
            pixelate: 0.0,
            edge_outline: false,
            flicker: 0.0,
            shake: 0.0,
            shake_speed: 50.0,
            neon_color: "#ff2fd0".into(),
            neon_glow: 60.0,
            neon_detail: 50.0,
            neon_dim: 45.0,
            neon_rainbow: false,
            neon_pulse: 0.0,
            split_tone: 0.0,
            isolate: false,
            isolate_color: "#e0102a".into(),
            isolate_range: 28.0,
            dir_blur: 0.0,
            dir_blur_angle: 0.0,
            tilt_shift: 0.0,
            fade: 0.0,
            s_curve: 0.0,
            glow: 0.0,
            vhs: 0.0,
            mirror_h: false,
            mirror_v: false,
            sketch: 0.0,
            echo: 0.0,
            auto_enhance: false,
            halation: 0.0,
            light_leak: 0.0,
            crt_scanlines: 0.0,
            bulge: 0.0,
            zoom_blur: 0.0,
        }
    }
}

impl VideoEffects {
    /// Strength passed to FFmpeg's temporal uniform noise filter.
    /// The echo-trail decay passed to FFmpeg's lagfun, as the graph rounds it.
    pub fn echo_decay(&self) -> Option<f64> {
        (self.echo > 0.5).then(|| ((0.5 + self.echo.clamp(0.0, 100.0) / 100.0 * 0.45) * 1000.0).round() / 1000.0)
    }

/// Frames of history the auto-enhance normalizer smooths over.
    pub fn enhance_history(&self) -> Option<u32> { self.auto_enhance.then_some(24) }

    pub fn grain_strength(&self) -> Option<f64> {
        (self.grain > 0.5).then_some(self.grain * 0.6)
    }

    pub fn pixel_size(&self) -> u32 {
        self.pixelate.clamp(0.0, 60.0) as u32
    }

    pub fn channel_shift(&self, height: u32) -> Option<i32> {
        let split = self.rgb_split.max(0.0) * (height as f64 / 1080.0);
        (split > 0.3).then(|| split.round_ties_even() as i32)
    }

    pub fn temperature_tint_gains(&self) -> Option<[f64; 3]> {
        let (t, n) = (self.temperature / 100.0, self.tint / 100.0);
        (t != 0.0 || n != 0.0).then_some([1.0 + 0.25 * t + 0.15 * n, 1.0 - 0.2 * n, 1.0 - 0.25 * t + 0.15 * n])
    }

    pub fn luminance_gamma(&self) -> Option<f64> {
        ((self.gamma - 100.0).abs() > 0.4).then(|| (self.gamma / 100.0).clamp(0.4, 2.5))
    }

    pub fn posterize_levels(&self) -> Option<u32> {
        let levels = self.posterize.clamp(0.0, 16.0) as u32;
        (levels >= 2).then_some(levels)
    }

    pub fn duotone_colors(&self) -> Option<[[u8; 3]; 2]> {
        self.duotone.then(|| {
            let [r, g, b, _] = crate::color::from_hex(&self.shadows).unwrap_or([0, 0, 0, 255]);
            let [wr, wg, wb, _] = crate::color::from_hex(&self.highlights).unwrap_or([255; 4]);
            [[r, g, b], [wr, wg, wb]]
        })
    }

    /// Applies a named look over a clean grade. Frame and stylize settings stay.
    pub fn apply_look(&mut self, name: &str) {
        let clean = Self::default();
        let keep = self.clone();
        *self = Self { zoom: keep.zoom, rotation: keep.rotation, fill_corners: keep.fill_corners,
            flip_horizontally: keep.flip_horizontally, flip_vertically: keep.flip_vertically,
            posterize: keep.posterize, duotone: keep.duotone, shadows: keep.shadows.clone(), highlights: keep.highlights.clone(),
            pixelate: keep.pixelate, edge_outline: keep.edge_outline, flicker: keep.flicker, shake: keep.shake,
            shake_speed: keep.shake_speed, neon_color: keep.neon_color.clone(), neon_glow: keep.neon_glow,
            neon_detail: keep.neon_detail, neon_dim: keep.neon_dim, neon_rainbow: keep.neon_rainbow, neon_pulse: keep.neon_pulse,
            isolate_color: keep.isolate_color.clone(),
            dir_blur: keep.dir_blur, dir_blur_angle: keep.dir_blur_angle, tilt_shift: keep.tilt_shift, glow: keep.glow,
            vhs: keep.vhs, mirror_h: keep.mirror_h, mirror_v: keep.mirror_v, sketch: keep.sketch, echo: keep.echo,
            halation: keep.halation, light_leak: keep.light_leak, crt_scanlines: keep.crt_scanlines,
            bulge: keep.bulge, zoom_blur: keep.zoom_blur, ..clean };
        match name {
            "4K contrast" => { self.contrast = 130.0; self.saturation = 125.0; self.vibrance = 35.0; self.sharpen = 55.0; self.gamma = 94.0; }
            "Purple neon" => { self.temperature = -35.0; self.tint = 55.0; self.saturation = 140.0; self.contrast = 118.0; self.gamma = 95.0; self.vignette = 85.0; }
            "Teal & orange" => { self.split_tone = 70.0; self.saturation = 118.0; self.contrast = 112.0; }
            "Red & black" => { self.isolate = true; self.isolate_color = "#e0102a".into(); self.isolate_range = 40.0; self.contrast = 140.0; self.brightness = -6.0; self.vignette = 70.0; }
            "Color pop" => { self.isolate = true; self.contrast = 112.0; self.saturation = 130.0; }
            _ => {}
        }
    }

    /// The look that matches the current sliders, if any.
    pub fn current_look(&self) -> Option<&'static str> {
        LOOKS.iter().copied().find(|look| { let mut probe = self.clone(); probe.apply_look(look); probe.grade_eq(self) })
    }

    fn grade_eq(&self, other: &Self) -> bool {
        serde_json::to_string(self).ok() == serde_json::to_string(other).ok()
    }
}

/// Median beat spacing and first beat, for a compact pulse expression.
pub fn beat_grid(beats: &[f64]) -> Option<(f64, f64)> {
    if beats.len() < 3 { return None; }
    let mut gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).filter(|g| *g > 0.2 && *g < 2.0).collect();
    if gaps.is_empty() { return None; }
    gaps.sort_by(f64::total_cmp);
    Some((gaps[gaps.len() / 2], beats[0]))
}

fn hex_rgb(hex: &str, fallback: [u8; 3]) -> [f64; 3] {
    let c = crate::color::from_hex(hex).map(|[r, g, b, _]| [r, g, b]).unwrap_or(fallback);
    c.map(|v| f64::from(v) / 255.0)
}

/// Neon edges as one self-contained branch of the effect chain: edges are
/// traced from the luma, tinted, stacked as a wide, a medium and a bright
/// core glow, and screened over the darkened picture.
#[derive(Debug, PartialEq, Serialize)]
pub struct Neon {
    pub color: [f64; 3],
    pub low: f64,
    pub high: f64,
    pub keep: f64,
    pub sigma: [f64; 3],
    pub gain: [f64; 2],
    pub rainbow: bool,
    /// Beat interval, first beat, and maximum gain above baseline.
    pub pulse: Option<[f64; 3]>,
}

pub fn neon_settings(fx: &VideoEffects, height: u32, beats: &[f64]) -> Neon {
    let scale = height as f64 / 1080.0;
    let round = |v: f64, digits: f64| (v * digits).round_ties_even() / digits;
    let detail = fx.neon_detail.clamp(0.0, 100.0) / 100.0;
    let glow = fx.neon_glow.clamp(0.0, 100.0) / 100.0;
    let pulse = beat_grid(beats).filter(|_| fx.neon_pulse > 0.5).map(|(period, phase)| {
        [round(period, 10000.0), round(phase, 10000.0), round(fx.neon_pulse.clamp(0.0, 100.0) * 0.015, 1000.0)]
    });
    Neon {
        color: hex_rgb(&fx.neon_color, [255, 47, 208]).map(|v| round(v, 1000.0)),
        low: round(0.14 - 0.11 * detail, 1000.0),
        high: round(0.34 - 0.24 * detail, 1000.0),
        keep: round(1.0 - fx.neon_dim.clamp(0.0, 100.0) / 100.0 * 0.85, 1000.0),
        sigma: [4.0 + 14.0 * glow, 1.5 + 4.0 * glow, 0.7].map(|v| round(v * scale, 100.0)),
        gain: [1.0 + 1.4 * glow, 1.0 + 0.9 * glow].map(|v| round(v, 1000.0)),
        rainbow: fx.neon_rainbow,
        pulse,
    }
}

fn neon_edges(fx: &VideoEffects, height: u32, beats: &[f64]) -> String {
    let Neon { color: [r, g, b], low, high, keep, sigma: [sigma_wide, sigma_mid, sigma_core],
        gain: [wide, mid], rainbow, pulse } = neon_settings(fx, height, beats);
    let rainbow = if rainbow { ",format=yuv444p,hue=h='t*90',format=gbrp" } else { "" };
    let mix = match pulse {
        Some([period, phase, depth]) => {
            format!("blend=all_expr='255-(255-A)*(255-min(255,B*(1+{depth:.3}*exp(-mod(T-{phase:.4}+{period:.4}*100,{period:.4})*7))))/255'")
        }
        None => "blend=all_mode=screen".into(),
    };
    format!("split=2[nzb][nze];[nze]format=gray,edgedetect=low={low:.3}:high={high:.3},format=gbrp,\
colorchannelmixer=rr={r:.3}:gg={g:.3}:bb={b:.3}{rainbow},split=3[nz1][nz2][nz3];\
[nz1]gblur=sigma={sigma_wide:.2},colorchannelmixer=rr={wide:.3}:gg={wide:.3}:bb={wide:.3}[nzw];\
[nz2]gblur=sigma={sigma_mid:.2},colorchannelmixer=rr={mid:.3}:gg={mid:.3}:bb={mid:.3}[nzm];\
[nz3]gblur=sigma={sigma_core:.2},lutrgb=r='min(255,val*1.7+40*gt(val,30))':g='min(255,val*1.7+40*gt(val,30))':b='min(255,val*1.7+40*gt(val,30))'[nzc];\
[nzw][nzm]blend=all_mode=addition[nzwm];[nzwm][nzc]blend=all_mode=addition[nzg];\
[nzb]format=gbrp,colorchannelmixer=rr={keep:.3}:gg={keep:.3}:bb={keep:.3}[nzd];[nzd][nzg]{mix},format=yuv420p")
}

/// Film-style noise that depends only on each frame's time, never on how
/// many frames came before, so a preview may start decoding anywhere and
/// still match the export. One noise frame twice the picture size is made
/// once; every frame shows a window of it chosen from its timestamp, added
/// around mid grey (`grainmerge`: A + B - 128, as `noise` adds to A).
fn noise_plate(width: u32, height: u32, strength: f64, flags: &str, tag: &str) -> String {
    let (half_w, half_h) = ((width / 2).max(1), (height / 2).max(1));
    let tick = "floor(t*1000+0.5)";
    format!("format=yuv420p,split=2[{tag}a][{tag}b];\
color=c=black:s={}x{}:r=1:d=1,format=yuv420p,lutyuv=y=128:u=128:v=128,noise=alls={strength:.1}{flags}[{tag}n];\
[{tag}b][{tag}n]overlay=x='-2*mod({tick}*7919,{half_w})':y='-2*mod({tick}*104729,{half_h})':eval=frame:format=yuv420[{tag}c];\
[{tag}a][{tag}c]blend=all_mode=grainmerge", width * 2, height * 2)
}

/// Joins neighbouring RGB sections (`format=gbrp,…,format=yuv420p`) so the
/// picture is converted to RGB and back once instead of once per effect.
pub fn merge_rgb_runs(filters: &mut Vec<String>) {
    const HEAD: &str = "format=gbrp,";
    const TAIL: &str = ",format=yuv420p";
    let simple = |f: &str| f.starts_with(HEAD) && f.ends_with(TAIL) && !f.contains('[') && !f.contains(';');
    let mut merged: Vec<String> = Vec::with_capacity(filters.len());
    for filter in filters.drain(..) {
        if let Some(last) = merged.last_mut() {
            if simple(last) && simple(&filter) {
                last.truncate(last.len() - TAIL.len());
                last.push(',');
                last.push_str(&filter[HEAD.len()..]);
                continue;
            }
        }
        merged.push(filter);
    }
    *filters = merged;
}

impl VideoEffects {
    pub fn filters(&self, width: u32, height: u32) -> Vec<String> { self.filters_timed(width, height, &[]) }

    /// The effect chain. `beats` are timeline beat times for beat-synced effects.
    pub fn filters_timed(&self, width: u32, height: u32, beats: &[f64]) -> Vec<String> {
        let mut filters = Vec::new();
        let scale = height as f64 / 1080.0;
        if self.blur > 0.0 { filters.push(format!("gblur=sigma={:.2}", self.blur * scale)); }
        if self.contrast != 100.0 || self.saturation != 100.0 {
            filters.push(format!("eq=contrast={:.3}:saturation={:.3}", self.contrast / 100.0, self.saturation / 100.0));
        }
        if self.brightness != 0.0 {
            let gain = (1.0 + self.brightness / 100.0).max(0.0);
            filters.push(format!("format=gbrp,colorchannelmixer=rr={gain:.4}:gg={gain:.4}:bb={gain:.4},format=yuv420p"));
        }
        if self.vibrance > 0.0 { filters.push(format!("vibrance=intensity={:.3}", self.vibrance / 50.0)); }
        let mut rgb = Vec::new();
        if let Some([r, g, b]) = self.temperature_tint_gains() {
            rgb.push(format!("colorchannelmixer=rr={r:.4}:gg={g:.4}:bb={b:.4}"));
        }
        let sepia = (self.sepia / 100.0).clamp(0.0, 1.0);
        if sepia > 0.005 {
            let channels = [("rr",0.393),("rg",0.769),("rb",0.189),("gr",0.349),("gg",0.686),
                ("gb",0.168),("br",0.272),("bg",0.534),("bb",0.131)];
            let values: Vec<_> = channels.iter().enumerate().map(|(i, (name, coefficient))| {
                let identity = if i % 4 == 0 { 1.0 - sepia } else { 0.0 };
                format!("{name}={:.4}", identity + sepia * coefficient)
            }).collect();
            rgb.push(format!("colorchannelmixer={}", values.join(":")));
        }
        let invert = (self.invert/100.0).clamp(0.0,1.0);
        if invert > 0.005 {
            let expr = format!("val*{:.4}+{:.3}", 1.0-2.0*invert, 255.0*invert);
            rgb.push(format!("lutrgb=r='{expr}':g='{expr}':b='{expr}'"));
        }
        if !rgb.is_empty() { filters.push(format!("format=gbrp,{},format=yuv420p", rgb.join(","))); }
        if self.split_tone > 0.5 {
            let a = (self.split_tone / 100.0).clamp(0.0, 1.0) * 0.35;
            filters.push(format!("format=gbrp,colorbalance=rs={:.3}:gs={:.3}:bs={:.3}:rh={:.3}:gh={:.3}:bh={:.3},format=yuv420p", -a, 0.1 * a, a, a, 0.35 * a, -a));
        }
        if self.isolate {
            let [r, g, b] = hex_rgb(&self.isolate_color, [224, 16, 42]).map(|v| (v * 255.0).round() as u8);
            let similarity = (self.isolate_range / 100.0 * 0.7).clamp(0.01, 1.0);
            filters.push(format!("format=rgb24,colorhold=color=0x{r:02x}{g:02x}{b:02x}:similarity={similarity:.3}:blend=0.1,format=yuv420p"));
        }
        if let Some(gamma) = self.luminance_gamma() { filters.push(format!("eq=gamma={gamma:.3}")); }
        if self.hue.abs() > 0.5 { filters.push(format!("hue=h={:.2}", self.hue.clamp(-180.0,180.0))); }
        if self.grayscale > 0.5 { filters.push(format!("hue=s={:.3}", 1.0-(self.grayscale/100.0).clamp(0.0,1.0))); }
        if self.auto_enhance { filters.push("format=gbrp,normalize=strength=0.85:smoothing=24,format=yuv420p".into()); }
        if self.s_curve.abs() > 0.5 {
            let v = self.s_curve.clamp(-100.0, 100.0) / 100.0 * 0.12;
            filters.push(format!("format=gbrp,curves=all='0/0 0.25/{:.4} 0.75/{:.4} 1/1',format=yuv420p", 0.25 - v, 0.75 + v));
        }
        if self.fade > 0.5 {
            let f = self.fade.clamp(0.0, 100.0) / 100.0 * 0.18;
            filters.push(format!("format=gbrp,curves=all='0/{f:.4} 1/{:.4}',format=yuv420p", 1.0 - f * 0.4));
        }
        if self.flip_horizontally { filters.push("hflip".into()); }
        if self.flip_vertically { filters.push("vflip".into()); }
        let even = |v: f64| (v / 2.0).round_ties_even() as u32 * 2;
        let (w, h) = (width as f64, height as f64);
        let mut zoom = (self.zoom/100.0).clamp(1.0,4.0);
        if self.rotation.abs() > 0.01 {
            let angle = self.rotation.clamp(-45.0,45.0).to_radians();
            filters.push(format!("rotate=a={angle:.5}:ow=iw:oh=ih:c=black:bilinear=1"));
            if self.fill_corners { zoom *= angle.cos() + angle.abs().sin() * (w/h).max(h/w); }
        }
        if zoom > 1.003 { filters.push(format!("scale={}:{}:flags=bicubic,crop={width}:{height}", even(w*zoom), even(h*zoom))); }
        if let Some(levels) = self.posterize_levels() {
            let lut = format!("floor(val*{levels}/256)*255/{}", levels-1);
            filters.push(format!("format=gbrp,lutrgb=r='{lut}':g='{lut}':b='{lut}',format=yuv420p"));
        }
        if let Some([dark, light]) = self.duotone_colors() {
            let curves: Vec<_> = ["r","g","b"].iter().enumerate().map(|(i, ch)|
                format!("{ch}='0/{:.3} 1/{:.3}'", dark[i] as f64/255.0, light[i] as f64/255.0)).collect();
            filters.push(format!("format=gbrp,hue=s=0,format=gbrp,curves={},format=yuv420p", curves.join(":")));
        }
        let px = self.pixel_size();
        if px >= 2 { filters.push(format!("scale=w='max(2,trunc(iw/{px}/2)*2)':h='max(2,trunc(ih/{px}/2)*2)':flags=area,scale={width}:{height}:flags=neighbor")); }
        if self.edge_outline { filters.push(neon_edges(self, height, beats)); }
        if self.dir_blur > 0.4 {
            filters.push(format!("dblur=angle={:.1}:radius={:.2}", self.dir_blur_angle.clamp(0.0, 180.0), (self.dir_blur.clamp(0.0, 60.0) * scale).max(0.5)));
        }
        if self.tilt_shift > 0.5 {
            let sigma = 2.0 + self.tilt_shift.clamp(0.0, 100.0) / 100.0 * 14.0 * scale;
            // The blur weight depends only on the row, so the mask is drawn
            // once and reused for every frame (a per-pixel blend expression
            // cost about 100 ms a frame at 1080p).
            let mask = "255*min(1,max(0,(abs(Y/H-0.5)-0.14)*3.2))";
            filters.push(format!("format=yuv420p,split=2[tsa][tsb];[tsb]gblur=sigma={sigma:.2}[tsc];\
color=c=black:s={width}x{height}:r=1:d=1,format=yuv420p,geq=lum='{mask}':cb='{mask}':cr='{mask}'[tsm];\
[tsa][tsc][tsm]maskedmerge,format=yuv420p"));
        }
        if self.glow > 0.5 {
            let g = self.glow.clamp(0.0, 100.0) / 100.0;
            filters.push(format!("split=2[gwa][gwb];[gwb]lutyuv=y='clip((val-105)*1.8,0,255)',gblur=sigma={:.2}[gwc];\
[gwa][gwc]blend=all_mode=screen:all_opacity={:.3}", (6.0 + 22.0 * g) * scale, 0.35 + 0.65 * g));
        }
        if self.halation > 0.5 {
            let h = self.halation.clamp(0.0, 100.0) / 100.0;
            let (qw, qh) = (((width / 4).max(2) / 2 * 2).max(2), ((height / 4).max(2) / 2 * 2).max(2));
            let sigma = ((2.0 + 7.0 * h) * scale).max(0.5);
            filters.push(format!("format=gbrp,split=2[hla][hlb];\
[hlb]lutrgb=r='clip((val-165)*3.2,0,255)':g='clip((val-215)*1.6,0,255)':b=0,scale={qw}:{qh}:flags=bilinear,gblur=sigma={sigma:.2},scale={width}:{height}:flags=bilinear[hlc];\
[hla][hlc]blend=all_mode=screen:all_opacity={:.3},format=yuv420p", 0.30 + 0.65 * h));
        }
        if self.light_leak > 0.5 {
            let l = self.light_leak.clamp(0.0, 100.0) / 100.0;
            let (gw, gh) = (((width / 4).max(8) / 2 * 2).max(8), ((height / 4).max(8) / 2 * 2).max(8));
            let (x0, y0) = (gw / 3, gh / 3);
            let (x1, y1) = ((gw * 5 / 6).max(x0 + 1), (gh * 4 / 5).max(y0 + 1));
            let (pw, ph) = (width * 2, height * 2);
            let (hw, hh) = ((width / 2).max(1), (height / 2).max(1));
            filters.push(format!("format=gbrp,split=2[lla][llb];\
gradients=s={gw}x{gh}:r=1:d=1:c0=0xff6a1a:c1=0xffb830:c2=0x000000:c3=0xff2a44:n=4:type=radial:x0={x0}:y0={y0}:x1={x1}:y1={y1}:seed=1:speed=0,\
scale={pw}:{ph}:flags=bilinear,format=gbrp[llp];\
[llb][llp]overlay=x='-{hw}*(1+sin(t*0.7))':y='-{hh}*(1+cos(t*0.5))':eval=frame:format=gbrp[llc];\
[lla][llc]blend=all_mode=screen:all_opacity={:.3},format=yuv420p", 0.20 + 0.65 * l));
        }
        if self.zoom_blur > 0.5 {
            let z = self.zoom_blur.clamp(0.0, 100.0) / 100.0;
            let tap = |step: f64| {
                let factor = 1.0 + step * z;
                (even(w * factor).max(width), even(h * factor).max(height))
            };
            let (w1, h1) = tap(0.06);
            let (w2, h2) = tap(0.12);
            let (w3, h3) = tap(0.18);
            let (w4, h4) = tap(0.24);
            filters.push(format!("split=5[zb0][zb1][zb2][zb3][zb4];\
[zb1]scale={w1}:{h1}:flags=bilinear,crop={width}:{height}[zbs1];\
[zb2]scale={w2}:{h2}:flags=bilinear,crop={width}:{height}[zbs2];\
[zb3]scale={w3}:{h3}:flags=bilinear,crop={width}:{height}[zbs3];\
[zb4]scale={w4}:{h4}:flags=bilinear,crop={width}:{height}[zbs4];\
[zb0][zbs1][zbs2][zbs3][zbs4]mix=inputs=5:weights='1.6 1.2 1.0 0.8 0.6'"));
        }
        if self.bulge.abs() > 0.5 {
            let b = self.bulge.clamp(-100.0, 100.0) / 100.0;
            filters.push(format!("lenscorrection=k1={:.4}:k2={:.4}:i=bilinear", -b * 0.5, -b * 0.15));
        }
        if self.crt_scanlines > 0.5 {
            let c = self.crt_scanlines.clamp(0.0, 100.0) / 100.0;
            let line_px = (3.0 * scale).round().max(2.0) as u32;
            let pat_h = ((height / line_px).max(2) / 2 * 2).max(2);
            filters.push(format!("format=yuv420p[crta];\
color=c=white:s=2x{pat_h}:r=1:d=1,format=yuv420p,geq=lum='if(mod(Y,2),255,40)':cb=128:cr=128,scale={width}:{height}:flags=neighbor[crtm];\
[crta][crtm]blend=c0_mode=multiply:c0_opacity={:.3}:c1_opacity=0:c2_opacity=0:eof_action=repeat", c * 0.85));
        }
        if self.sketch > 0.5 {
            filters.push(format!("split=2[ska][skb];[skb]format=gray,edgedetect=low=0.06:high=0.2,negate,format=yuv420p[skc];\
[ska][skc]blend=c0_mode=multiply:c0_opacity={:.3}:c1_opacity=0:c2_opacity=0", self.sketch.clamp(0.0, 100.0) / 100.0));
        }
        if let Some(decay) = self.echo_decay() {
            filters.push(format!("lagfun=decay={decay:.3}"));
        }
        if self.vhs > 0.5 {
            let v = self.vhs.clamp(0.0, 100.0) / 100.0;
            let shift = ((1.0 + 5.0 * v) * scale).round_ties_even() as i32;
            filters.push(format!("chromashift=crh={}:cbh={shift},gblur=sigma={:.2}:steps=1,\
drawgrid=y=0:h={}:t=1:c=black@{:.3},{}", -shift, 0.3 + 0.7 * v, ((4.0 * scale).round() as i32).max(2), 0.12 + 0.28 * v,
                noise_plate(width, height, 6.0 + 14.0 * v, "", "vhn")));
        }
        let (even_w, even_h) = (width / 2 * 2, height / 2 * 2);
        if self.mirror_h {
            filters.push(format!("split=2[mha][mhb];[mha]crop=trunc(iw/4)*2:ih:0:0[mhl];[mhb]crop=trunc(iw/4)*2:ih:0:0,hflip[mhr];[mhl][mhr]hstack,scale={even_w}:{even_h}"));
        }
        if self.mirror_v {
            filters.push(format!("split=2[mva][mvb];[mva]crop=iw:trunc(ih/4)*2:0:0[mvt];[mvb]crop=iw:trunc(ih/4)*2:0:0,vflip[mvu];[mvt][mvu]vstack,scale={even_w}:{even_h}"));
        }
        if self.flicker > 0.4 { filters.push(format!("eq=brightness='{:.4}*sin(t*37)*sin(t*91+1.3)':eval=frame", (self.flicker/100.0)*0.45*0.5)); }
        let shake = (self.shake/100.0).clamp(0.0,0.1);
        if shake > 0.0005 {
            let speed = self.shake_speed.clamp(10.0,100.0)/50.0;
            filters.push(format!("scale={}:{}:flags=bicubic", even(w*(1.0+2.0*shake)), even(h*(1.0+2.0*shake))));
            filters.push(format!("crop={width}:{height}:x='(in_w-out_w)/2+{:.2}*sin(t*{:.3})':y='(in_h-out_h)/2+{:.2}*sin(t*{:.3}+2)'", shake*w,47.0*speed,shake*h,61.0*speed));
        }
        if let Some(px) = self.channel_shift(height) {
            filters.push(format!("format=gbrp,rgbashift=rh=-{px}:bh={px},format=yuv420p"));
        }
        if self.sharpen > 0.5 { filters.push(format!("unsharp=lx=5:ly=5:la={:.3}", self.sharpen/50.0)); }
        if let Some(noise) = self.grain_strength() { filters.push(noise_plate(width, height, noise, ":allf=u", "grn")); }
        if self.vignette > 0.5 { filters.push(format!("vignette=angle={:.4}", std::f64::consts::PI*(0.5-self.vignette*0.00375))); }
        filters
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Adjustment {
    pub start: f64, pub end: f64,
    #[serde(rename = "bri")] pub brightness: f64,
    #[serde(rename = "con")] pub contrast: f64,
    #[serde(rename = "sat")] pub saturation: f64,
    pub hue: f64, pub blur: f64,
    /// Impact effects that hit at the start and fade out over the range:
    /// camera shake, white flash and zoom punch (percent).
    pub shake: f64, pub flash: f64, pub punch: f64,
    /// Timeline row chosen by dragging; None lets the timeline pack it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
}

/// Impact presets: (name, shake, flash, zoom punch, length in seconds).
pub const IMPACTS: [(&str, f64, f64, f64, f64); 4] = [
    ("Impact hit", 55.0, 45.0, 18.0, 0.45), ("Flash", 0.0, 80.0, 0.0, 0.3),
    ("Zoom punch", 0.0, 0.0, 25.0, 0.4), ("Shake", 70.0, 0.0, 0.0, 0.6)];

impl Adjustment {
    pub fn impact(name: &str, at: f64) -> Option<Self> {
        let &(_, shake, flash, punch, length) = IMPACTS.iter().find(|i| i.0 == name)?;
        Some(Self { start: at.max(0.0), end: at.max(0.0) + length, shake, flash, punch, ..Default::default() })
    }
    pub fn is_impact(&self) -> bool { self.shake > 0.0 || self.flash > 0.0 || self.punch > 0.0 }
}

impl Default for Adjustment {
    fn default() -> Self {
        Self { start: 0.0, end: 5.0, brightness: 0.0, contrast: 100.0, saturation: 100.0, hue: 0.0, blur: 0.0, shake: 0.0, flash: 0.0, punch: 0.0, row: None }
    }
}

impl Adjustment {
    pub fn filter_range(&self) -> Option<(f64, f64)> {
        let start = self.start.max(0.0);
        if self.end <= start { return None; }
        Some((start, self.end))
    }

    pub fn filters(&self, width: u32, height: u32) -> Vec<String> {
        let mut filters = Vec::new();
        let Some((start, end)) = self.filter_range() else { return filters; };
        // An effect added on a frame includes that frame. Times print to the
        // microsecond, less 0.1 ms, so a frame at 65/30 s (2.1666…) is never
        // rounded out; frames are at least 4 ms apart, so no earlier frame gets in.
        let start = (start - 0.0001).max(0.0);
        let when = format!("enable='gte(t,{start:.9})*lt(t,{end:.9})'");
        if self.brightness != 0.0 || self.contrast != 100.0 || self.saturation != 100.0 {
            filters.push(format!("eq=brightness={:.3}:contrast={:.3}:saturation={:.3}:{when}",
                (self.brightness/100.0).clamp(-1.0,1.0), (self.contrast/100.0).clamp(0.0,2.0), (self.saturation/100.0).clamp(0.0,3.0)));
        }
        if self.hue != 0.0 { filters.push(format!("hue=h={:.2}:{when}", self.hue.clamp(-180.0,180.0))); }
        let blur = self.blur.clamp(0.0,60.0)*height as f64/1080.0;
        if blur > 0.01 { filters.push(format!("gblur=sigma={blur:.2}:{when}")); }
        let length = (end - start).max(0.05);
        let inside = format!("gte(t,{start:.9})*lt(t,{end:.9})");
        let decay = format!("pow(max(0,1-max(0,t-{start:.6})/{length:.6}),2)");
        if self.flash > 0.5 {
            filters.push(format!("eq=brightness='{:.3}*{decay}':eval=frame:{when}", (self.flash / 100.0).clamp(0.0, 1.0) * 0.85));
        }
        if self.punch > 0.5 || self.shake > 0.5 {
            // The frame grows for the punch (and a little margin for the
            // shake), then is cropped back to size around a jittered center.
            let punch = (self.punch / 100.0).clamp(0.0, 1.0);
            let shake = (self.shake / 100.0).clamp(0.0, 1.0) * 0.035;
            let zoom = format!("(1+{inside}*({punch:.3}*{decay}+{:.4}))", shake * 2.0);
            filters.push(format!("scale=w='trunc(iw*{zoom}/2)*2':h='trunc(ih*{zoom}/2)*2':eval=frame"));
            filters.push(format!("crop=w={0}:h={1}:x='(in_w-{0})/2+{inside}*{decay}*{2:.4}*{0}*sin(t*71)':y='(in_h-{1})/2+{inside}*{decay}*{2:.4}*{1}*cos(t*53)'",
                width, height, shake));
        }
        filters
    }
}

/// Adds an impact at `at`, or on each beat in the next 8 seconds. Returns how many.
pub fn add_impacts(project: &mut crate::model::Project, name: &str, at: f64, on_beats: bool, beats: &[f64]) -> usize {
    let times: Vec<f64> = if on_beats && !beats.is_empty() {
        beats.iter().copied().filter(|b| *b >= at - 0.01 && *b < at + 8.0).collect()
    } else { vec![at] };
    let end = project.duration();
    let mut added = 0;
    for t in times {
        if t >= end { continue; }
        if let Some(mut hit) = Adjustment::impact(name, t) {
            // Never past the timeline. On the very last frame, start just early
            hit.end = hit.end.min(end);
            let fps = project.fps.max(1.0);
            let last_tick = ((end * fps - 1e-7).ceil() - 1.0).max(0.0) / fps;
            hit.start = hit.start.min(last_tick);
            project.adjustments.push(hit);
            added += 1;
        }
    }
    if added > 0 { project.show_adjustments = true; }
    added
}

#[cfg(test)]
mod tests {
    /// The window an effect's `enable` gives, read back from its filter.
    fn window(adjustment: &super::Adjustment) -> (f64, f64) {
        let filters = adjustment.filters(1920, 1080);
        let predicate = filters.iter().find_map(|f| f.split("gte(t,").nth(1)).unwrap();
        let (start, end) = predicate.split_once(")*lt(t,").unwrap();
        (start.parse().unwrap(), end.split(')').next().unwrap().parse().unwrap())
    }
    #[test]
    fn high_rate_last_frame_and_cut_frames_belong_to_one_effect() {
        let mut p = crate::model::Project::default();
        p.fps = 120.0;
        p.clips.push(serde_json::from_value(serde_json::json!({"path":"a.mp4","name":"a","fps":120.0,"width":1920,"height":1080,"has_audio":false,"source_start":0.0,"source_end":1.0})).unwrap());
        super::add_impacts(&mut p, "Flash", 119.0 / 120.0, false, &[]);
        let (start, end) = window(&p.adjustments[0]);
        let t = 119.0 / 120.0;
        assert!(start <= t && t < end && start > 118.0 / 120.0, "{start}..{end}");
        // Back to back: the cut frame belongs only to the incoming layer.
        let out = super::Adjustment { start: 0.0, end: 1.0, brightness: 20.0, ..Default::default() };
        let inc = super::Adjustment { start: 1.0, end: 2.0, brightness: -20.0, ..Default::default() };
        let (o, i) = (window(&out), window(&inc));
        assert!(!(1.0 < o.1) && i.0 <= 1.0 && 1.0 < i.1);
    }

    #[test]
    fn an_effect_added_on_a_frame_includes_that_frame() {
        for frame in [64u32, 65, 5] {
            let t = frame as f64 / 30.0;
            let flash = super::Adjustment::impact("Flash", t).unwrap();
            let (start, end) = window(&flash);
            assert!(start <= t && t <= end, "frame {frame} at {t} outside {start}..{end}");
            assert!(start > (frame as f64 - 1.0) / 30.0, "frame {} must stay out", frame - 1);
        }
    }

    #[test]
    fn short_effects_stay_inside_the_timeline_and_never_grow_when_shortened() {
        let mut p = crate::model::Project::default();
        p.clips.push(serde_json::from_value::<crate::model::Clip>(serde_json::json!({"path":"a.mp4","name":"a","fps":30.0,"width":1920,"height":1080,"has_audio":false,"source_start":0.0,"source_end":1.0})).unwrap());
        assert_eq!(super::add_impacts(&mut p, "Flash", 0.94, false, &[]), 1);
        let (a, b) = (p.adjustments[0].start, p.adjustments[0].end);
        assert!(b <= 1.0 + 1e-9);
        let drag = crate::items::drag(&p, crate::items::Item::Adjustment(0), crate::items::Handle::Right, -0.02, 100.0,
            false, 0.0, 1.0, Default::default(), true);
        assert!(drag.end <= b && drag.end > a, "shortened to {}..{} from {a}..{b}", drag.start, drag.end);
        // The very last frame still gets a visible flash.
        let mut q = crate::model::Project::default();
        q.clips.push(serde_json::from_value::<crate::model::Clip>(serde_json::json!({"path":"a.mp4","name":"a","fps":30.0,"width":1920,"height":1080,"has_audio":false,"source_start":0.0,"source_end":0.2})).unwrap());
        super::add_impacts(&mut q, "Flash", 0.199, false, &[]);
        let hit = &q.adjustments[0];
        assert!(hit.end <= 0.2 + 1e-9 && hit.filter_range().is_some());
    }

    use super::*;

    #[test]
    fn filters_match_python_211_reference() {
        // Generated from Sl-Envy 2.1.1 video_filters and adjust_filters at 640x360.
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/video_fx_211.json")).unwrap();
        let style: VideoEffects = serde_json::from_value(fixture["style"].clone()).unwrap();
        let adj: Adjustment = serde_json::from_value(fixture["adjustment"].clone()).unwrap();
        // The reference's edge outline (edgedetect colormix) flattened the picture into
        // dark color; it is now the neon edges branch, checked separately below.
        let reference = fixture["filters"].as_str().unwrap();
        let old_edge = "edgedetect=mode=colormix:high=0.25:low=0.08,format=yuv420p";
        let ours = style.filters(640,360).join(",");
        assert!(ours.contains("[nzd][nzg]blend=all_mode=screen"));
        let neon = neon_edges(&style, 360, &[]);
        // Grain is now time-seeded (noise_plate) so previews can seek; the
        // reference used frame-counting temporal noise.
        let grain = noise_plate(640, 360, style.grain_strength().unwrap(), ":allf=u", "grn");
        let grain_strength = style.grain_strength().unwrap();
        assert_eq!(ours.replace(&neon, old_edge).replace(&grain, &format!("noise=alls={grain_strength:.1}:allf=t+u")), reference);
        // Windows now print to the microsecond and open 0.1 ms early, so an
        // effect added on a frame includes it (see an_effect_added_on_a_frame…).
        let reference_adjust = fixture["adjust_filters"].as_str().unwrap()
            .replace("between(t,1.000,3.500)", "gte(t,0.999900000)*lt(t,3.500000000)");
        assert_eq!(adj.filters(640,360).join(","), reference_adjust);
    }
    #[test]
    fn default_effects_add_no_filters_and_new_looks_do() {
        assert!(VideoEffects::default().filters(1280, 720).is_empty());
        let mut fx = VideoEffects::default();
        fx.glow = 50.0;
        assert!(fx.filters(1280, 720).join(",").contains("blend=all_mode=screen"));
    }

    /// Each added look must be accepted by the real ffmpeg, keep the picture
    /// size and change the picture.
    #[test]
    fn every_added_look_renders_in_real_ffmpeg() {
        let ffmpeg = crate::media::ffmpeg_path();
        let render = |fx: &VideoEffects| -> Option<Vec<u8>> {
            let chain = fx.filters(640, 360).join(",");
            let vf = if chain.is_empty() { "format=yuv420p".to_string() } else { format!("format=yuv420p,{chain}") };
            let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-f", "lavfi", "-i",
                "testsrc2=size=640x360:rate=10:d=2", "-vf", &vf, "-frames:v", "8", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .output().ok()?;
            assert!(out.status.success(), "ffmpeg rejected {vf}: {}", String::from_utf8_lossy(&out.stderr));
            Some(out.stdout)
        };
        let Some(base) = render(&VideoEffects::default()) else { eprintln!("ffmpeg unavailable; skipped"); return; };
        assert_eq!(base.len(), 640 * 360 * 3 * 8);
        let looks: Vec<(&str, Box<dyn Fn(&mut VideoEffects)>)> = vec![
            ("auto enhance", Box::new(|f| f.auto_enhance = true)),
            ("s-curve", Box::new(|f| f.s_curve = 70.0)),
            ("matte fade", Box::new(|f| f.fade = 70.0)),
            ("glow", Box::new(|f| f.glow = 70.0)),
            ("directional blur", Box::new(|f| { f.dir_blur = 20.0; f.dir_blur_angle = 45.0; })),
            ("tilt-shift", Box::new(|f| f.tilt_shift = 80.0)),
            ("vhs", Box::new(|f| f.vhs = 70.0)),
            ("sketch", Box::new(|f| f.sketch = 100.0)),
            ("echo", Box::new(|f| f.echo = 80.0)),
            ("mirror h", Box::new(|f| f.mirror_h = true)),
            ("mirror v", Box::new(|f| f.mirror_v = true)),
        ];
        for (name, set) in looks {
            let mut fx = VideoEffects::default();
            set(&mut fx);
            let out = render(&fx).unwrap();
            assert_eq!(out.len(), base.len(), "{name} changed the picture size");
            assert_ne!(out, base, "{name} left the picture unchanged");
        }
    }

    #[test]
    fn wishlist_effects_default_empty_and_render_in_real_ffmpeg() {
        // Old project files omitting the 5 new fields deserialize to defaults with no filters.
        let legacy: VideoEffects = serde_json::from_str("{}").unwrap();
        assert!(legacy.filters(1280, 720).is_empty());
        assert_eq!(legacy.halation, 0.0);
        assert_eq!(legacy.light_leak, 0.0);
        assert_eq!(legacy.crt_scanlines, 0.0);
        assert_eq!(legacy.bulge, 0.0);
        assert_eq!(legacy.zoom_blur, 0.0);

        let ffmpeg = crate::media::ffmpeg_path();
        let render = |fx: &VideoEffects| -> Option<Vec<u8>> {
            let chain = fx.filters(640, 360).join(",");
            let vf = if chain.is_empty() { "format=yuv420p".to_string() } else { format!("format=yuv420p,{chain}") };
            let out = std::process::Command::new(&ffmpeg).args(["-v", "error", "-f", "lavfi", "-i",
                "testsrc2=size=640x360:rate=10:d=2", "-vf", &vf, "-frames:v", "8", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .output().ok()?;
            assert!(out.status.success(), "ffmpeg rejected {vf}: {}", String::from_utf8_lossy(&out.stderr));
            Some(out.stdout)
        };
        let Some(base) = render(&VideoEffects::default()) else { eprintln!("ffmpeg unavailable; skipped"); return; };
        assert_eq!(base.len(), 640 * 360 * 3 * 8);
        let cases: Vec<(&str, Box<dyn Fn(&mut VideoEffects)>)> = vec![
            ("halation", Box::new(|f| f.halation = 75.0)),
            ("light leak", Box::new(|f| f.light_leak = 65.0)),
            ("crt scanlines", Box::new(|f| f.crt_scanlines = 80.0)),
            ("bulge", Box::new(|f| f.bulge = 70.0)),
            ("pinch", Box::new(|f| f.bulge = -70.0)),
            ("zoom blur", Box::new(|f| f.zoom_blur = 80.0)),
            ("all five combined", Box::new(|f| {
                f.halation = 60.0; f.light_leak = 50.0; f.crt_scanlines = 60.0; f.bulge = 40.0; f.zoom_blur = 50.0;
            })),
        ];
        for (name, set) in cases {
            let mut fx = VideoEffects::default();
            set(&mut fx);
            assert!(!fx.filters(640, 360).is_empty(), "{name} emitted no filters");
            let out = render(&fx).unwrap();
            assert_eq!(out.len(), base.len(), "{name} changed the picture size");
            assert_ne!(out, base, "{name} left the picture unchanged");
        }
    }
}
