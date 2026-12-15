//! Resolve only the current selection's advertised Inspector properties.
//! Both the read path and the draft path use the manual editor's schema.
use super::{commands::proposal, plain, Turn};
use serde_json::Value;
use sl_envy_engine::{
    inspect::{inspect, Control, Property},
    items::Item,
    model::Project,
    session::{Edit, Session},
};

fn value_text(property: &Property) -> String {
    match &property.value {
        Value::String(s) => s.clone(),
        Value::Bool(b) => {
            if *b {
                "on".into()
            } else {
                "off".into()
            }
        }
        Value::Number(n) => {
            let unit = match property.control {
                Control::Number { unit, .. } => unit,
                _ => "",
            };
            let number = n.as_f64().unwrap_or_default();
            let formatted = format!("{number:.6}");
            format!(
                "{}{}",
                formatted.trim_end_matches('0').trim_end_matches('.'),
                unit
            )
        }
        other => other.to_string(),
    }
}

fn parse(property: &Property, raw: &str) -> Result<Value, String> {
    let text = raw.trim();
    let lower = text.to_lowercase();
    match property.control {
        Control::Info => Err(format!("{} is read-only.", property.label)),
        Control::Text { multiline } => {
            if text.is_empty()
                || text.len() > 4096
                || text
                    .chars()
                    .any(|c| c.is_control() && !(multiline && c == '\n'))
            {
                return Err("Use nonempty text up to 4096 bytes.".into());
            }
            Ok(text.into())
        }
        Control::Color => Err("Choose the color in the editor.".into()),
        Control::Toggle => match lower.as_str() {
            "on" | "yes" | "true" => Ok(true.into()),
            "off" | "no" | "false" => Ok(false.into()),
            _ => Err("Choose on or off.".into()),
        },
        Control::Number { min, max, unit, .. } => {
            let raw = lower.as_str();
            let suffixes: &[&str] = match unit {
                "s" => &["seconds", "second", "secs", "sec", "s"],
                "ms" => &[
                    "milliseconds",
                    "millisecond",
                    "ms",
                    "seconds",
                    "second",
                    "s",
                ],
                "×" => &["x", "×", "%"],
                "%" => &["%"],
                "°" => &["degrees", "degree", "°"],
                _ => &[],
            };
            let suffix = suffixes
                .iter()
                .copied()
                .find(|s| raw.ends_with(s))
                .unwrap_or("");
            let n = raw
                .strip_suffix(suffix)
                .unwrap()
                .trim_end()
                .parse::<f64>()
                .map_err(|_| format!("Enter a number for {} in {unit}.", property.label))?;
            let n = match (unit, suffix) {
                ("×", "%") => n / 100.,
                ("ms", "s" | "second" | "seconds") => n * 1000.,
                _ => n,
            };
            if !n.is_finite()
                || !(min..=max).contains(&n)
                || (property.key == "track" && n.fract() != 0.)
            {
                return Err(format!(
                    "Choose {} between {min}{unit} and {max}{unit}.",
                    property.label
                ));
            }
            Ok(n.into())
        }
    }
}

fn matches_key(property: &Property, key: &str) -> bool {
    key == property.key
        || key == property.key.replace('_', " ")
        || key == property.label.to_lowercase()
        || matches!(
            (property.key, key),
            ("muted", "mute") | ("fade_ms", "fade") | ("width_pct", "width")
        )
}

pub(super) fn route(
    command: &str,
    request: &str,
    p: &Project,
    selection: Option<Item>,
) -> Result<Option<Turn>, String> {
    let (body, write) = if let Some(body) = command.strip_prefix("set inspector ") {
        (body, true)
    } else if let Some(body) = command
        .strip_prefix("read inspector ")
        .or_else(|| command.strip_prefix("what is the inspector "))
    {
        (body, false)
    } else if matches!(
        command,
        "inspect selection" | "inspect selected item" | "list inspector properties"
    ) {
        ("", false)
    } else {
        return Ok(None);
    };
    let item = selection.ok_or("Select a timeline item to inspect first.")?;
    let shown = inspect(p, item).ok_or("This selection has no Inspector properties.")?;
    if body.is_empty() {
        let lines = shown
            .properties
            .iter()
            .map(|field| format!("{} = {}", field.label, value_text(field)))
            .collect::<Vec<_>>();
        return Ok(Some(plain(format!(
            "{} · {}\n{}",
            shown.kind,
            shown.title,
            lines.join("\n")
        ))));
    }
    // An Inspector label can itself contain " to ", as can the new caption.
    // Locate the first separator that follows a complete property label.
    let find = |key: &str| {
        shown
            .properties
            .iter()
            .find(|field| matches_key(field, key.trim()))
    };
    let (property, separator) = if write {
        body.match_indices(" to ")
            .find_map(|(i, _)| find(&body[..i]).map(|property| (property, i)))
    } else {
        find(body).map(|property| (property, 0))
    }
    .ok_or_else(|| {
        format!(
            "{} has no such field. Ask “inspect selection” for the available fields.",
            shown.kind
        )
    })?;
    let current = value_text(property);
    if !write {
        return Ok(Some(plain(format!(
            "{} · {} = {current}",
            shown.title, property.label
        ))));
    }
    let raw = if matches!(property.control, Control::Text { .. }) {
        let n = body[..separator].matches(" to ").count();
        let offset = request
            .as_bytes()
            .windows(4)
            .enumerate()
            .filter(|(_, w)| w.eq_ignore_ascii_case(b" to "))
            .nth(n)
            .ok_or("Enter a value after “to”.")?
            .0;
        &request[offset + 4..]
    } else {
        &body[separator + 4..]
    };
    let value = parse(property, raw)?;
    let edit = Edit::Set {
        item,
        key: property.key.to_string(),
        value,
    };
    let Some(next) = Session::preview_edit(p, edit)? else {
        return Ok(Some(plain(format!(
            "{} already has that value.",
            property.label
        ))));
    };
    let after = inspect(&next, item).ok_or("The selected item changed.")?;
    let updated = after
        .properties
        .iter()
        .find(|v| v.key == property.key)
        .ok_or("The field changed.")?;
    let title = format!("{} · {}", shown.kind, property.label);
    let detail = format!("{} · {} → {}", shown.title, current, value_text(updated));
    proposal(p, next, &title, detail, vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafts::Patch;
    use serde_json::json;
    fn fixture() -> Project {
        let mut project:Project=serde_json::from_value(json!({
            "clips":[{"name":"Take","path":"video.mp4","fps":24,"width":640,"height":360,"has_audio":true,"source_start":0,"source_end":6}],
            "lyrics":[{"text":"First","start":0,"end":3}]
        })).unwrap();
        project.images.push(Default::default());
        project
            .audio_tracks
            .push(sl_envy_engine::model::AudioTrack {
                length: 6.,
                ..Default::default()
            });
        project.slows.push(sl_envy_engine::slow::Range {
            start: 1.,
            end: 3.,
            speed: 0.75,
            row: None,
        });
        project
    }
    fn ask(request: &str, p: &Project, item: Item) -> Result<Turn, String> {
        let lower = request.to_lowercase();
        route(super::super::direct_command(&lower), request, p, Some(item)).map(Option::unwrap)
    }
    #[test]
    fn every_property_can_be_read_and_every_editable_property_can_be_drafted() {
        let p = fixture();
        let mut counts = (0, 0);
        for item in [
            Item::Clip(0),
            Item::Lyric(0),
            Item::Audio(0),
            Item::Image(0),
            Item::Slow(0),
        ] {
            let shown = inspect(&p, item).unwrap();
            let summary = ask("inspect selection", &p, item).unwrap();
            for property in &shown.properties {
                assert!(summary.reply.contains(property.label));
                let read = ask(&format!("read inspector {}", property.label), &p, item).unwrap();
                assert!(read.drafts.is_empty() && read.action.is_none());
                assert!(read.reply.contains(&value_text(property)));
                let value = match property.control {
                    Control::Info => {
                        counts.1 += 1;
                        assert!(
                            ask(&format!("set inspector {} to 1", property.label), &p, item)
                                .is_err()
                        );
                        continue;
                    }
                    Control::Text { .. } => "Back to Me!",
                    Control::Toggle => "on",
                    Control::Number { .. } => match property.key {
                        "source_end" | "end" | "length" => "2.5s",
                        "speed" => "125%",
                        "volume" => "65%",
                        "fade_ms" => "0.75s",
                        "track" => "2",
                        "rotation" => "-20°",
                        "x_pct" | "y_pct" | "opacity" | "width_pct" => "35%",
                        "blur" => "7",
                        _ => "0.5s",
                    },
                    _ => panic!("add a sample for {}", property.key),
                };
                let request = format!("Set Inspector {} to {value}", property.label);
                let turn = ask(&request, &p, item).unwrap_or_else(|err| panic!("{request}: {err}"));
                assert_eq!(turn.drafts.len(), 1, "{item:?} {request}");
                let next = &turn.drafts[0].project;
                let patch = Patch::between(&p, next, &[]).unwrap();
                assert!(patch.check(&p).is_ok());
                assert!(patch.check(next).is_err());
                let actual = inspect(next, item)
                    .unwrap()
                    .properties
                    .into_iter()
                    .find(|v| v.key == property.key)
                    .unwrap();
                assert_ne!(property.value, actual.value);
                if matches!(property.control, Control::Text { .. }) {
                    assert_eq!(actual.value, "Back to Me!")
                }
                if property.key == "fade_ms" {
                    assert_eq!(actual.value, 750.)
                }
                if property.key == "speed" {
                    assert_eq!(actual.value, 1.25)
                }
                counts.0 += 1;
            }
        }
        assert_eq!(counts, (35, 3));
    }
    #[test]
    fn rejects_wrong_targets_locks_and_units_without_side_effects() {
        let mut p = fixture();
        let clip = Item::Clip(0);
        for phrase in [
            "set inspector speed to 500%",
            "set inspector fade in to NaN",
            "set inspector fade in to 5ms",
            "set inspector track to 1.5",
            "set inspector speed to 1x and mute",
            "set inspector muted to maybe",
            "set inspector text to Test",
        ] {
            assert!(ask(phrase, &p, clip).is_err(), "{phrase}");
        }
        assert!(route("inspect selection", "", &p, None).is_err());
        assert!(ask("inspect selection", &p, Item::Clip(4)).is_err());
        p.lock_lyrics = true;
        assert!(ask("set inspector text to Example", &p, Item::Lyric(0)).is_err());
        assert_eq!(p.lyrics[0].text, "First");
        for request in [
            "never set inspector speed to 2x",
            "how do i set inspector speed to 2x",
            "do not change inspector",
        ] {
            assert!(route(request, request, &p, Some(clip)).unwrap().is_none());
        }
    }
}
