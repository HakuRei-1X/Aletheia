use crate::model::Lyric;

pub fn parse_timestamp(raw: &str) -> Option<f64> {
    let text = raw.trim().replace(',', ".");
    let parts: Vec<_> = text.split(':').collect();
    if parts.len() != 3 { return None; }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let s: f64 = parts[2].parse().ok()?;
    if !(0.0..60.0).contains(&m) || !(0.0..60.0).contains(&s) || h < 0.0 { return None; }
    let seconds = h * 3600.0 + m * 60.0 + s;
    seconds.is_finite().then_some(seconds)
}

pub fn parse_srt(input: &str) -> Vec<Lyric> {
    let mut result = Vec::new();
    let mut rows = input.trim_start_matches('\u{feff}').lines();
    while let Some(first) = rows.find(|line| !line.trim().is_empty()) {
        let mut block = rows.by_ref().take_while(|line| !line.trim().is_empty());
        let timing = if first.contains("-->") { first } else { block.next().unwrap_or("") };
        let text = block.collect::<Vec<_>>();
        let Some((a,b)) = timing.split_once("-->") else { continue };
        let (Some(start),Some(end)) = (parse_timestamp(a),parse_timestamp(b)) else { continue };
        if end > start && !text.is_empty() {
            let text = text.join("\n");
            result.push(Lyric { confidence: None, estimated: None, reviewed: false, color: None, start, end, text, look: None, look_overrides: Default::default(), keyframes: Vec::new(), row: None });
        }
    }
    result.sort_by(|a,b|a.start.total_cmp(&b.start));
    result
}

pub fn timecode(t: f64) -> String {
    let ms = (t.max(0.0)*1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}",ms/3_600_000,ms/60_000%60,ms/1000%60,ms%1000)
}

pub fn parse_playhead(raw: &str) -> Option<f64> {
    let raw = raw.trim();
    let seconds = match raw.matches(':').count() {
        0 => raw.replace(',', ".").parse().ok()?,
        1 => {
            let (minutes, seconds) = raw.split_once(':')?;
            let minutes = minutes.parse::<u32>().ok()?;
            let seconds = seconds.replace(',', ".").parse::<f64>().ok()?;
            if !(0.0..60.0).contains(&seconds) { return None; }
            f64::from(minutes) * 60.0 + seconds
        }
        _ => parse_timestamp(raw)?,
    };
    (seconds.is_finite() && seconds >= 0.0).then_some(seconds)
}

pub fn short_timecode(seconds: f64) -> String {
    let time = (seconds.max(0.0) * 1000.0).round() as u64;
    let whole = format!("{}:{:02}", time / 60000, time / 1000 % 60);
    if time % 1000 == 0 { whole } else { format!("{whole}.{:03}", time % 1000) }
}

pub fn to_srt(lines:&[Lyric]) -> String {
    let mut s = String::new();
    for (i,line) in lines.iter().enumerate() {
        s.push_str(&format!("{}\n{} --> {}\n{}\n\n", i+1,timecode(line.start),timecode(line.end),line.text));
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn playhead_accepts_short_and_full_timecodes() {
        use super::*;
        assert_eq!(parse_playhead("1:23.5"), Some(83.5));
        assert_eq!(parse_playhead("01:01:23,500"), Some(3683.5));
        assert_eq!(parse_playhead("83.5"), Some(83.5));
        for invalid in ["1:60", "NaN", "inf", "-1", ""] {
            assert_eq!(parse_playhead(invalid), None);
        }
    }

    use super::*;
    #[test]
    fn srt_skips_empty_separators_and_nonfinite_cues() {
        let lines = parse_srt("\u{feff}\r\n1\r\n00:00:01,000 --> 00:00:02,000\r\nFirst\r\n \t\r\n2\r\n00:00:02,000 --> inf:00:00\r\nInvalid\r\n\r\n3\r\n00:00:03,000 --> 00:00:04,000\r\nThird");
        assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["First", "Third"]);
        assert_eq!(parse_timestamp("1e308:00:00"), None);
    }

    #[test]
    fn round_trip_srt() {
        let lines = parse_srt("1\n00:00:01,500 --> 00:00:03,000\nTHE\nFOR YES\n\n");
        assert_eq!(lines.len(),1);
        assert_eq!(lines[0].text,"THE\nFOR YES");
        assert_eq!(parse_srt(&to_srt(&lines)).len(),1);
    }
}
