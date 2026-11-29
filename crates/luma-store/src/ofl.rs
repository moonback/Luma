//! Importeur des profils Open Fixture Library (JSON).
use luma_model::{Attr, ChannelDef, ChannelRange, Mode, Profile, WheelSlot, Rgb};
use serde_json::Value;
use std::collections::BTreeMap;

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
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
fn attr(name: &str, channel: &Value) -> Attr {
    let capability_type = channel.get("capability").map(|v| text(v, "type")).unwrap_or_default();
    let logical_types = channel.get("logicalChannels").and_then(Value::as_array)
        .map(|items| items.iter().map(|item| item.get("ranges").and_then(Value::as_array)
            .map(|rs| rs.iter().map(|r| text(r, "type")).collect::<Vec<_>>().join(" "))
            .unwrap_or_default()).collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    let s = format!("{} {} {} {}", name, text(channel, "type"), capability_type, logical_types).to_ascii_lowercase();
    let compact = s.replace(' ', "").replace('-', "").replace('_', "");
    if compact.contains("panfine") { Attr::PanFine }
    else if compact.contains("tiltfine") { Attr::TiltFine }
    else if compact.contains("pan") { Attr::Pan }
    else if compact.contains("tilt") { Attr::Tilt }
    else if compact.contains("dimmer") || compact.contains("intensity") { Attr::Dimmer }
    else if compact.contains("red") || compact.contains("coloraddred") { Attr::Red }
    else if compact.contains("green") || compact.contains("coloraddgreen") { Attr::Green }
    else if compact.contains("blue") || compact.contains("coloraddblue") { Attr::Blue }
    else if compact.contains("white") { Attr::White }
    else if compact.contains("amber") { Attr::Amber }
    else if compact.contains("uv") || compact.contains("ultraviolet") { Attr::Uv }
    else if compact.contains("strobe") || compact.contains("shutter") { Attr::Strobe }
    else { Attr::Special }
}
fn default_value(v: &Value) -> u8 {
    v.get("dmxValue").and_then(Value::as_u64)
        .or_else(|| v.as_u64()).unwrap_or(0).min(255) as u8
}
fn ranges(channel: &Value) -> Vec<ChannelRange> {
    let mut out = Vec::new();
    if let Some(logical) = channel.get("logicalChannels").and_then(Value::as_array) {
        for item in logical {
            let label = text(item, "name");
            if let Some(rs) = item.get("ranges").and_then(Value::as_array) {
                for r in rs {
                    if let Some(bounds) = r.get("dmxRange").and_then(Value::as_array) {
                        if bounds.len() == 2 {
                            let from = bounds[0].as_u64().unwrap_or(0).min(255) as u8;
                            let to = bounds[1].as_u64().unwrap_or(255).min(255) as u8;
                            let suffix = text(r, "type");
                            let name = if label.is_empty() { suffix } else if suffix.is_empty() { label.clone() } else { format!("{label} — {suffix}") };
                            out.push(ChannelRange { from, to, name });
                        }
                    }
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(cap) = channel.get("capability") {
            if let Some(bounds) = cap.get("dmxRange").and_then(Value::as_array) {
                if bounds.len() == 2 {
                    out.push(ChannelRange {
                        from: bounds[0].as_u64().unwrap_or(0).min(255) as u8,
                        to: bounds[1].as_u64().unwrap_or(255).min(255) as u8,
                        name: text(cap, "type"),
                    });
                }
            }
        }
    }
    out
}
fn parse_wheels(v: &Value) -> BTreeMap<String, Vec<WheelSlot>> {
    let mut wheels = BTreeMap::new();
    let Some(obj) = v.as_object() else { return wheels };
    for (wheel_name, wheel) in obj {
        let kind = wheel_name.to_ascii_lowercase();
        let key = if kind.contains("color") { "color" } else if kind.contains("gobo") { "gobo" } else if kind.contains("prism") { "prism" } else if kind.contains("effect") { "effect" } else { "wheel" };
        let Some(slots) = wheel.get("slots").and_then(Value::as_object) else { continue };
        let mut parsed = Vec::new();
        let count = slots.len().max(1);
        for (slot_name, slot) in slots {
            let bounds = slot.get("slotNumber").and_then(Value::as_array);
            let explicit = bounds.filter(|a| a.len() == 2)
                .map(|a| (a[0].as_u64().unwrap_or(0).min(255) as u8, a[1].as_u64().unwrap_or(255).min(255) as u8));
            let (from, to) = explicit.unwrap_or_else(|| {
                let index = slot.get("slotNumber").and_then(Value::as_u64).unwrap_or(0) as usize;
                let first = index.saturating_mul(256) / count;
                let last = ((index + 1).saturating_mul(256) / count).saturating_sub(1);
                (first.min(255) as u8, last.max(first).min(255) as u8)
            });
            let color = slot.get("color").or_else(|| slot.get("colors")).and_then(Value::as_str).and_then(Rgb::parse);
            parsed.push(WheelSlot { name: slot_name.clone(), color, from, to });
        }
        if !parsed.is_empty() { wheels.insert(key.to_string(), parsed); }
    }
    wheels
}

/// Convertit un document fixture OFL en profil Luma.
pub fn parse_ofl(json: &str) -> Result<Profile, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| format!("JSON OFL invalide : {e}"))?;
    let manufacturer = text(&root, "manufacturer");
    let model = text(&root, "name");
    if manufacturer.trim().is_empty() || model.trim().is_empty() {
        return Err("Profil OFL incomplet : fabricant ou nom absent".into());
    }
    let channels = root.get("availableChannels").and_then(Value::as_object)
        .ok_or_else(|| "Profil OFL sans availableChannels".to_string())?;
    if channels.is_empty() { return Err("Profil OFL sans canal".into()); }
    let mut fine_aliases: BTreeMap<String, (String, Attr)> = BTreeMap::new();
    for (coarse_name, value) in channels {
        let coarse_attr = attr(coarse_name, value);
        let fine_attr = match coarse_attr { Attr::Pan => Some(Attr::PanFine), Attr::Tilt => Some(Attr::TiltFine), _ => None };
        if let (Some(fine_attr), Some(aliases)) = (fine_attr, value.get("fineChannelAliases").and_then(Value::as_array)) {
            for alias in aliases.iter().filter_map(Value::as_str) {
                fine_aliases.insert(alias.to_string(), (coarse_name.clone(), fine_attr));
            }
        }
    }
    let mut channel_defs = BTreeMap::new();
    for (name, value) in channels {
        let a = fine_aliases.get(name).map(|(_, fine)| *fine).unwrap_or_else(|| attr(name, value));
        let fine_of = fine_aliases.get(name).map(|(coarse, _)| coarse.clone()).or_else(|| match a {
            Attr::PanFine => Some("Pan".into()),
            Attr::TiltFine => Some("Tilt".into()),
            _ => None,
        });
        channel_defs.insert(name.clone(), ChannelDef {
            attr: a,
            name: name.clone(),
            default: default_value(value.get("default").unwrap_or(&Value::Null)),
            ranges: ranges(value),
            fine_of,
        });
    }
    let mut modes = Vec::new();
    if let Some(items) = root.get("modes").and_then(Value::as_array) {
        for item in items {
            let name = text(item, "name");
            let mut defs = Vec::new();
            if let Some(names) = item.get("channels").and_then(Value::as_array) {
                for entry in names {
                    if let Some(channel_name) = entry.as_str() {
                        if let Some(def) = channel_defs.get(channel_name) {
                            defs.push(def.clone());
                        } else if let Some((coarse, fine_attr)) = fine_aliases.get(channel_name) {
                            defs.push(ChannelDef {
                                attr: *fine_attr,
                                name: channel_name.to_string(),
                                default: 0,
                                ranges: Vec::new(),
                                fine_of: Some(coarse.clone()),
                            });
                        }
                    }
                }
            }
            if !defs.is_empty() {
                modes.push(Mode { name: if name.is_empty() { format!("Mode {}", modes.len()+1) } else { name }, channels: defs });
            }
        }
    }
    if modes.is_empty() {
        modes.push(Mode { name: "Default".into(), channels: channel_defs.values().cloned().collect() });
    }
    let categories = root.get("categories").and_then(Value::as_array).cloned().unwrap_or_default();
    let kind = categories.iter().filter_map(Value::as_str).next().unwrap_or("other").to_ascii_lowercase().replace(' ', "_");
    let id = format!("ofl-{}-{}", slug(&manufacturer), slug(&model));
    Ok(Profile {
        id,
        manufacturer,
        model,
        kind,
        modes,
        wheels: parse_wheels(root.get("wheels").unwrap_or(&Value::Null)),
        source: "ofl".into(),
        source_license: Some("CC0-1.0".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_ofl_modes_ranges_and_wheels() {
        let json = r##"{
          "manufacturer":"Acme","name":"Color Wash","categories":["Moving Head"],
          "availableChannels":{
            "Pan":{"capability":{"type":"Pan"},"default":{"dmxValue":128}},
            "Pan fine":{"capability":{"type":"Pan fine"}},
            "Dimmer":{"capability":{"type":"Intensity"},"logicalChannels":[{"name":"Intensity","ranges":[{"dmxRange":[0,255],"type":"Intensity"}]}]}
          },
          "modes":[{"name":"8ch","channels":["Pan","Pan fine","Dimmer"]}],
          "wheels":{"Color Wheel 1":{"slots":{"Red":{"slotNumber":[0,0],"color":"#ff0000"}}}}
        }"##;
        let p = parse_ofl(json).unwrap();
        assert_eq!(p.id, "ofl-acme-color-wash");
        assert_eq!(p.modes[0].channels.len(), 3);
        assert_eq!(p.modes[0].channels[1].attr, Attr::PanFine);
        assert_eq!(p.modes[0].channels[2].ranges[0].to, 255);
        assert_eq!(p.wheels["color"][0].color, Some(Rgb::new(255,0,0)));
        assert_eq!(p.source_license.as_deref(), Some("CC0-1.0"));
    }
}
