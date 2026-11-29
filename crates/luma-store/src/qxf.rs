//! Importeur des définitions de projecteurs QLC+ (.qxf).
//! Les capacités QXF sont conservées comme plages DMX ; les modes référencent les canaux par index.

use luma_model::{Attr, ChannelDef, ChannelRange, Mode, Profile};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

#[derive(Default)]
struct RawChannel {
    name: String,
    group: String,
    default: u8,
    ranges: Vec<ChannelRange>,
}

#[derive(Default)]
struct RawMode {
    name: String,
    channels: Vec<usize>,
}

fn attr(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    e.attributes().flatten()
        .find(|a| a.key.local_name().as_ref().as_bytes() == key)
        .map(|a| a.normalized_value().into_owned())
}

fn number(value: Option<String>) -> u8 {
    value.and_then(|s| s.parse::<u16>().ok()).unwrap_or(0).min(255) as u8
}

fn classify(name: &str, group: &str) -> Attr {
    let n = name.to_ascii_lowercase().replace(' ', "").replace('-', "").replace('_', "");
    let g = group.to_ascii_lowercase();
    if n.contains("panfine") { Attr::PanFine }
    else if n.contains("tiltfine") { Attr::TiltFine }
    else if n.contains("pan") || g.contains("position") && n.contains("horizontal") { Attr::Pan }
    else if n.contains("tilt") || g.contains("position") && n.contains("vertical") { Attr::Tilt }
    else if n.contains("dimmer") || n.contains("intensity") || g.contains("intensity") { Attr::Dimmer }
    else if n.contains("red") || n == "r" { Attr::Red }
    else if n.contains("green") || n == "g" { Attr::Green }
    else if n.contains("blue") || n == "b" { Attr::Blue }
    else if n.contains("white") { Attr::White }
    else if n.contains("amber") { Attr::Amber }
    else if n.contains("uv") || n.contains("ultraviolet") { Attr::Uv }
    else if n.contains("strobe") || n.contains("shutter") { Attr::Strobe }
    else { Attr::Special }
}

fn slug(value: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in value.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn kind(value: &str) -> String {
    let s = value.to_ascii_lowercase();
    let result = if s.contains("moving") || s.contains("head") { "moving_head" }
    else if s.contains("wash") { "wash" }
    else if s.contains("spot") { "spot" }
    else if s.contains("beam") { "beam" }
    else if s.contains("bar") { "bar" }
    else if s.contains("matrix") { "matrix" }
    else if s.contains("strobe") { "strobe" }
    else if s.contains("laser") { "laser" }
    else if s.contains("dimmer") { "dimmer" }
    else { "par" };
    result.to_string()
}

/// Parse un fichier QXF et retourne un profil Luma. Les fichiers sans définition exploitable sont refusés.
pub fn parse_qxf(xml: &str) -> Result<Profile, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut manufacturer = String::new();
    let mut model = String::new();
    let mut fixture_type = String::new();
    let mut channels: Vec<RawChannel> = Vec::new();
    let mut modes: Vec<RawMode> = Vec::new();
    let mut in_channels = false;
    let mut in_modes = false;
    let mut current_channel: Option<RawChannel> = None;
    let mut current_mode: Option<RawMode> = None;
    let mut pending_range: Option<ChannelRange> = None;
    let mut text_target = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = e.local_name();
                match tag.as_ref() {
                    "FixtureDefinition" | "Fixture" => {
                        manufacturer = attr(&e, b"Manufacturer").or_else(|| attr(&e, &reader, b"manufacturer")).unwrap_or(manufacturer);
                        model = attr(&e, &reader, b"Model").or_else(|| attr(&e, &reader, b"Name")).unwrap_or(model);
                        fixture_type = attr(&e, &reader, b"Type").or_else(|| attr(&e, &reader, b"type")).unwrap_or(fixture_type);
                    }
                    "Channels" => in_channels = true,
                    "Modes" => in_modes = true,
                    "Channel" if in_channels => {
                        current_channel = Some(RawChannel {
                            name: attr(&e, &reader, b"Name").unwrap_or_else(|| format!("Canal {}", channels.len() + 1)),
                            group: attr(&e, &reader, "Group").unwrap_or_default(),
                            default: number(attr(&e, &reader, b"Default")),
                            ranges: Vec::new(),
                        });
                    }
                    "Mode" if in_modes => {
                        current_mode = Some(RawMode { name: attr(&e, &reader, b"Name").unwrap_or_else(|| format!("Mode {}", modes.len() + 1)), channels: Vec::new() });
                    }
                    "Channel" if in_modes => {
                        if let (Some(mode), Some(index)) = (&mut current_mode, attr(&e, &reader, b"Number").and_then(|s| s.parse::<usize>().ok())) {
                            mode.channels.push(index);
                        }
                    }
                    "Capability" if current_channel.is_some() => {
                        pending_range = Some(ChannelRange {
                            from: number(attr(&e, &reader, b"Min")),
                            to: number(attr(&e, &reader, b"Max")),
                            name: String::new(),
                        });
                        text_target = "Capability".into();
                    }
                    "Group" if current_channel.is_some() => text_target = "Group".into(),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = e.local_name();
                match tag.as_ref() {
                    "FixtureDefinition" | "Fixture" => {
                        manufacturer = attr(&e, &reader, b"Manufacturer").or_else(|| attr(&e, &reader, b"manufacturer")).unwrap_or(manufacturer);
                        model = attr(&e, &reader, b"Model").or_else(|| attr(&e, &reader, b"Name")).unwrap_or(model);
                        fixture_type = attr(&e, &reader, b"Type").or_else(|| attr(&e, &reader, b"type")).unwrap_or(fixture_type);
                    }
                    "Channel" if in_channels => channels.push(RawChannel {
                        name: attr(&e, &reader, b"Name").unwrap_or_else(|| format!("Canal {}", channels.len() + 1)),
                        group: attr(&e, &reader, "Group").unwrap_or_default(),
                        default: number(attr(&e, &reader, b"Default")),
                        ranges: Vec::new(),
                    }),
                    "Channel" if in_modes => {
                        if let (Some(mode), Some(index)) = (&mut current_mode, attr(&e, &reader, b"Number").and_then(|s| s.parse::<usize>().ok())) {
                            mode.channels.push(index);
                        }
                    }
                    "Capability" if current_channel.is_some() => {
                        if let Some(channel) = &mut current_channel {
                            channel.ranges.push(ChannelRange {
                                from: number(attr(&e, &reader, b"Min")),
                                to: number(attr(&e, &reader, b"Max")),
                                name: attr(&e, &reader, b"Preset").unwrap_or_default(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                let raw = std::str::from_utf8(e.as_ref()).map_err(|e| format!("Texte QXF non UTF-8 : {e}"))?;
                let value = quick_xml::escape::unescape(raw).map_err(|e| format!("Texte QXF invalide : {e}"))?.into_owned();
                match text_target.as_str() {
                    "Group" => if let Some(ch) = &mut current_channel { ch.group = value; },
                    "Capability" => if let Some(range) = &mut pending_range { range.name = value; },
                    _ => {}
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "Channel" if in_channels => {
                    if let Some(channel) = current_channel.take() { channels.push(channel); }
                    text_target.clear();
                }
                "Capability" => {
                    if let (Some(channel), Some(range)) = (&mut current_channel, pending_range.take()) {
                        channel.ranges.push(range);
                    }
                    text_target.clear();
                }
                "Group" => text_target.clear(),
                "Mode" if in_modes => {
                    if let Some(mode) = current_mode.take() { modes.push(mode); }
                }
                "Channels" => in_channels = false,
                "Modes" => in_modes = false,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("QXF XML invalide : {e}")),
        }
    }

    if manufacturer.trim().is_empty() || model.trim().is_empty() || channels.is_empty() {
        return Err("QXF incomplet : fabricant, modèle ou canaux absents".into());
    }
    if modes.is_empty() {
        modes.push(RawMode { name: "Default".into(), channels: (0..channels.len()).collect() });
    }
    let modes: Vec<Mode> = modes.into_iter().map(|m| {
        let selected = if m.channels.is_empty() { (0..channels.len()).collect() } else { m.channels };
        let defs = selected.into_iter().filter_map(|i| channels.get(i)).map(|c| {
            let a = classify(&c.name, &c.group);
            let fine_of = match a {
                Attr::PanFine => Some("Pan".into()),
                Attr::TiltFine => Some("Tilt".into()),
                _ => None,
            };
            ChannelDef { attr: a, name: c.name.clone(), default: c.default, ranges: c.ranges.clone(), fine_of }
        }).collect();
        Mode { name: m.name, channels: defs }
    }).collect();
    if modes.iter().all(|m| m.channels.is_empty()) {
        return Err("QXF sans canaux utilisables".into());
    }
    let id = format!("qlcplus-{}-{}", slug(&manufacturer), slug(&model));
    Ok(Profile {
        id,
        manufacturer,
        model,
        kind: kind(&fixture_type),
        modes,
        wheels: Default::default(),
        source: "qlcplus".into(),
        source_license: Some("Apache-2.0".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_qxf_channels_ranges_and_modes() {
        let xml = r#"<FixtureDefinition Manufacturer="Acme" Model="Wash 100" Type="Moving Head">
          <Channels>
            <Channel Name="Pan" Group="Position" Default="128"><Capability Min="0" Max="255">Pan</Capability></Channel>
            <Channel Name="Pan fine" Group="Position"/>
            <Channel Name="Dimmer" Group="Intensity"/>
          </Channels>
          <Modes>
            <Mode Name="Basic"><Channel Number="0"/><Channel Number="2"/></Mode>
            <Mode Name="Fine"><Channel Number="0"/><Channel Number="1"/><Channel Number="2"/></Mode>
          </Modes>
        </FixtureDefinition>"#;
        let p = parse_qxf(xml).unwrap();
        assert_eq!(p.id, "qlcplus-acme-wash-100");
        assert_eq!(p.modes.len(), 2);
        assert_eq!(p.modes[0].channels.len(), 2);
        assert_eq!(p.modes[1].channels[1].attr, Attr::PanFine);
        assert_eq!(p.modes[1].channels[0].ranges[0].to, 255);
        assert_eq!(p.source_license.as_deref(), Some("Apache-2.0"));
    }
}
