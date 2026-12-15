use crate::model::Project;
use std::process::Command;

#[derive(Clone,Copy,PartialEq,Default)]
pub enum Platform { #[default] Custom, TikTok, Android, Reel, Story }

#[derive(Clone,Copy,PartialEq,Default)]
pub enum Quality { Fast, High, #[default] Maximum }

#[derive(Clone,Copy)]
pub struct Settings { pub platform: Platform, pub quality: Quality, pub multiplier: f64 }

impl Default for Settings {
    fn default()->Self { Self { platform:Platform::Custom,quality:Quality::Maximum,multiplier:1.0 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoder { Nvenc, Amf, QuickSync, Cpu }

impl Encoder {
    pub fn candidates(hardware: bool) -> &'static [Self] {
        if hardware { &[Self::Nvenc, Self::Amf, Self::QuickSync, Self::Cpu] } else { &[Self::Cpu] }
    }

    pub fn codec(self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::Amf => "h264_amf",
            Self::QuickSync => "h264_qsv",
            Self::Cpu => "libx264",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Nvenc => "NVIDIA NVENC",
            Self::Amf => "AMD AMF",
            Self::QuickSync => "Intel QSV",
            Self::Cpu => "CPU",
        }
    }
}

impl Settings {
    // Work on the queued snapshot so choosing a destination preserves the editor canvas.
    pub fn apply_dimensions(self,p:&mut Project) {
        if self.platform==Platform::Custom {return;}
        p.fps=p.fps.min(60.0);
        let short=p.export_width.min(p.export_height);
        if short>1080 {
            let resize=|n| ((n as f64*540.0/short as f64).round_ties_even() as u32)*2;
            p.export_width=resize(p.export_width);
            p.export_height=resize(p.export_height);
        }
    }

    /// Peak video bitrate in megabits per second.
    pub fn rate(self,p:&Project)->f64 {
        if self.platform==Platform::Custom {
            let base=match self.quality { Quality::Fast=>8.0, Quality::High=>18.0,Quality::Maximum=>30.0 };
            let pixels=p.export_height as f64*p.export_width as f64/(1920.0*1080.0);
            let cadence = (p.fps / 60.0).clamp(1.0, 2.0);
            return (base*self.multiplier*pixels.clamp(0.35,4.0).powf(0.8)*cadence).min(240.0);
        }
        let (low,high,size):(f64,f64,f64)=match self.platform {
            Platform::TikTok=>(12.0,15.0,287.0),Platform::Android=>(12.0,15.0,72.0),
            Platform::Reel=>(12.0,15.0,1000.0),Platform::Story=>(10.0,12.0,100.0),Platform::Custom=>unreachable!()
        };
        let cap=if p.fps>30.5 {high} else {low};
        cap.min((size*8.0*0.92/p.duration()-0.13).max(1.5))
    }

    pub fn configure(self,cmd:&mut Command,p:&Project,encoder:Encoder) {
        let platform=self.platform!=Platform::Custom;
        let shift=if platform {2} else {(3.0*self.multiplier.log2()).round_ties_even() as i32};
        let rate=self.rate(p);
        cmd.args(["-c:v", encoder.codec()]);
        if encoder == Encoder::Nvenc {
            let (preset,cq,look)=match self.quality {
                Quality::Fast=>("p4",23,"0"),Quality::High=>("p5",19,"20"),Quality::Maximum=>("p7",16,"32")
            };
            cmd.args(["-preset",preset,"-tune","hq","-rc","vbr","-cq"]).arg((cq-shift).max(10).to_string())
                .args(["-b:v","0","-bf","3"]);
            if self.quality!=Quality::Fast {cmd.args(["-spatial-aq","1","-temporal-aq","1","-rc-lookahead",look]);}
        } else if matches!(encoder, Encoder::Amf | Encoder::QuickSync) {
            let (amd, intel) = match self.quality {
                Quality::Fast => ("speed", "veryfast"),
                Quality::High => ("balanced", "medium"),
                Quality::Maximum => ("quality", "slow"),
            };
            if encoder == Encoder::Amf {
                cmd.args(["-usage", "transcoding", "-quality", amd, "-rc", "vbr_peak"]);
            } else {
                cmd.args(["-preset", intel]);
            }
            // Target below the existing maximum to leave headroom for VBR.
            cmd.arg("-b:v").arg(format!("{:.2}M", rate * 0.85));
        } else {
            let (preset,crf)=match self.quality {Quality::Fast=>("veryfast",22),Quality::High=>("medium",18),Quality::Maximum=>("slow",15)};
            cmd.args(["-preset",preset,"-crf"]).arg((crf-shift).max(8).to_string()).args(["-aq-mode","3"]);
        }
        cmd.arg("-maxrate").arg(format!("{rate:.1}M")).arg("-bufsize").arg(format!("{:.1}M",rate*2.0))
            .args(["-profile:v","high","-pix_fmt","yuv420p","-c:a","aac","-b:a",if platform {"128k"} else {"256k"}]);
        if platform {
            cmd.args(["-ar","48000","-g"]).arg((p.fps*2.0).round_ties_even().max(1.0).to_string());
            if encoder == Encoder::Cpu {cmd.args(["-flags","+cgop"]);}
        }
        if p.export_height>=720 {cmd.args(["-colorspace","bt709","-color_primaries","bt709","-color_trc","bt709","-color_range","tv"]);}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_1440p120_scales_rate_but_platforms_keep_their_limits() {
        let mut p=Project{export_width:2560, export_height:1440, fps:120.0,..Project::default()};
        let mut settings=Settings::default();
        assert!((94.0..96.0).contains(&settings.rate(&p)));
        settings.multiplier=4.0;
        assert_eq!(settings.rate(&p),240.0);
        settings.platform=Platform::Reel;
        settings.apply_dimensions(&mut p);
        assert_eq!((p.export_width,p.export_height,p.fps),(1920,1080,60.0));
        assert!(settings.rate(&p)<=15.0);
    }
    #[test]
    fn automatic_choices_use_distinct_h264_options_and_always_end_in_cpu() {
        use Encoder::*;
        assert_eq!(Encoder::candidates(false), &[Cpu]);
        assert_eq!(Encoder::candidates(true), &[Nvenc, Amf, QuickSync, Cpu]);
        for (quality, amd, intel) in [(Quality::Fast,"speed","veryfast"), (Quality::High,"balanced","medium"), (Quality::Maximum,"quality","slow")] {
            for &encoder in Encoder::candidates(true) {
                let mut cmd = Command::new("ffmpeg");
                Settings { quality, ..Settings::default() }.configure(&mut cmd, &Project::default(), encoder);
                let args: Vec<_> = cmd.get_args().map(|s| s.to_str().unwrap()).collect();
                let pair = |k, v| args.windows(2).any(|a| a == [k, v]);
                assert!(pair("-c:v", encoder.codec()) && pair("-pix_fmt", "yuv420p") && pair("-c:a", "aac"));
                assert_eq!(args.contains(&"-cq"), encoder == Nvenc);
                assert_eq!(args.contains(&"-crf"), encoder == Cpu);
                assert_eq!(pair("-rc", "vbr_peak"), encoder == Amf);
                if encoder == Amf { assert!(pair("-quality", amd)); }
                if encoder == QuickSync { assert!(pair("-preset", intel)); }
            }
        }
    }

    #[test]
    fn android_long_export_matches_reference_budget() {
        let mut p=Project { export_width:2160,export_height:3840,fps:120.0,..Default::default() };
        p.lyrics.push(crate::model::Lyric { start:0.0,end:120.0,text:"end".into(),color:None,confidence:None,estimated:None, reviewed: false,look:None,look_overrides:Default::default(),keyframes:vec![],row:None });
        let s=Settings { platform:Platform::Android,..Default::default() };
        s.apply_dimensions(&mut p);
        assert_eq!((p.export_width,p.export_height,p.fps),(1080,1920,60.0));
        assert!((s.rate(&p)-4.286).abs()<0.0001);
    }
    #[test]
    #[ignore = "requires ffmpeg with libx264/AAC and ffprobe"]
    fn reel_preset_produces_tagged_h264_and_48khz_aac() {
        let dir=tempfile::tempdir().unwrap();
        let path=dir.path().join("reel.mp4");
        let settings=Settings { platform:Platform::Reel,quality:Quality::High,multiplier:1.0 };
        let mut p=Project {export_width:64,export_height:720,fps:120.0,..Default::default()};
        settings.apply_dimensions(&mut p);
        let mut cmd=crate::media::background_ffmpeg();
        cmd.args(["-loglevel","error","-f","lavfi","-i","color=size=64x720:rate=60","-f","lavfi","-i","sine=sample_rate=44100"]);
        settings.configure(&mut cmd,&p,Encoder::Cpu);
        let result=cmd.args(["-t","0.3"]).arg(&path).output().unwrap();
        assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
        let info=Command::new("ffprobe").args(["-v","error","-show_streams","-of","json"]).arg(path).output().unwrap();
        let metadata:serde_json::Value=serde_json::from_slice(&info.stdout).unwrap();
        let video=&metadata["streams"][0]; let audio=&metadata["streams"][1];
        assert_eq!(video["codec_name"],"h264"); assert_eq!(video["color_space"],"bt709");
        assert_eq!(video["r_frame_rate"],"60/1"); assert_eq!(audio["codec_name"],"aac"); assert_eq!(audio["sample_rate"],"48000");
    }

}
