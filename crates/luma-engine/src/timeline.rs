//! Couche 2 : lecture d'une séquence de timeline à l'instant `t` (fonctions pures), et REC Lumière.
//! Tout est fonction de (séquence, t) : même séquence + même horloge ⇒ même lumière.

use luma_model::{Block, BlockKind, Memory, PanTilt, Position, Rgb, SeqTrack, TrackTarget};
use serde::Serialize;
use std::collections::HashMap;

/// Ce qu'une piste impose à un projecteur : chaque attribut est optionnel (bloc partiel).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Look {
    /// 0..=1
    pub level: Option<f32>,
    pub color: Option<Rgb>,
}

pub(crate) fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k.clamp(0.0, 1.0)).round() as u8;
    Rgb::new(l(a.r, b.r), l(a.g, b.g), l(a.b, b.b))
}

/// Bloc actif d'une piste : celui qui a commencé le plus tard (à égalité, le dernier de la liste).
pub fn active(track: &SeqTrack, t: u64) -> Option<&Block> {
    track.blocks.iter().filter(|b| b.covers(t)).max_by_key(|b| b.start_ms)
}

fn keyframe_level(keys: &[(u32, u8)], dt: u64) -> f32 {
    let dt = dt as f32;
    let Some(first) = keys.first() else { return 0.0 };
    if dt <= first.0 as f32 {
        return first.1 as f32 / 100.0;
    }
    for w in keys.windows(2) {
        let ((t0, l0), (t1, l1)) = (w[0], w[1]);
        if dt <= t1 as f32 {
            let k = if t1 > t0 { (dt - t0 as f32) / (t1 - t0) as f32 } else { 1.0 };
            return (l0 as f32 + (l1 as f32 - l0 as f32) * k) / 100.0;
        }
    }
    keys.last().map_or(0.0, |k| k.1 as f32 / 100.0)
}

/// Valeur du bloc avant intensité et fondus.
fn raw(b: &Block, t: u64, fixture: &str, memory: &dyn Fn(&str) -> Option<Memory>) -> Option<Look> {
    let dt = t - b.start_ms;
    Some(match &b.kind {
        BlockKind::Color { color } => Look { level: Some(1.0), color: Some(*color) },
        BlockKind::Bicolor { color1, color2 } => {
            // « Instantané » n'a pas de sens pour un passage de couleur : il se fait en linéaire.
            let interp = if b.interpolation == luma_model::Interp::Smooth { luma_model::Interp::Smooth } else { luma_model::Interp::Linear };
            Look { level: Some(1.0), color: Some(mix(*color1, *color2, interp.shape(dt as f32 / b.duration_ms as f32))) }
        }
        BlockKind::Black => Look { level: Some(0.0), color: None },
        BlockKind::Recorded { color, keyframes } => Look { level: Some(keyframe_level(keyframes, dt)), color: Some(*color) },
        BlockKind::Memory { memory_id } => {
            let v = *memory(memory_id)?.values.get(fixture)?;
            Look { level: v.level.map(|l| l as f32 / 100.0), color: v.color }
        }
        BlockKind::Position { .. } | BlockKind::Effect { .. } => return None,
    })
}

/// Enveloppe de sortie (1 hors du fondu de sortie).
fn fade_out(b: &Block, t: u64) -> f32 {
    let left = b.end_ms() - t;
    if b.fade_out_ms > 0 && left <= b.fade_out_ms as u64 { b.interpolation.shape(left as f32 / b.fade_out_ms as f32) } else { 1.0 }
}

/// Ce que la piste impose au projecteur à l'instant `t`.
/// Le fondu d'entrée part de l'état atteint juste avant le bloc (bloc précédent de la piste, ou noir).
pub fn look(track: &SeqTrack, t: u64, fixture: &str, memory: &dyn Fn(&str) -> Option<Memory>) -> Option<Look> {
    let b = active(track, t)?;
    let base = raw(b, t, fixture, memory)?;
    let mut level = base.level.map(|l| l * b.intensity as f32 / 100.0);
    let mut color = base.color;
    let dt = t - b.start_ms;
    if b.fade_in_ms > 0 && dt < b.fade_in_ms as u64 {
        let k = b.interpolation.shape(dt as f32 / b.fade_in_ms as f32);
        let from = if b.start_ms > 0 { look(track, b.start_ms - 1, fixture, memory) } else { None }.unwrap_or_default();
        level = level.map(|l| from.level.unwrap_or(0.0) + (l - from.level.unwrap_or(0.0)) * k);
        if let (Some(a), Some(c)) = (from.color, color) {
            color = Some(mix(a, c, k));
        }
    }
    level = level.map(|l| l * fade_out(b, t));
    Some(Look { level, color })
}

/// Position imposée par un bloc Position (sans fondu).
pub fn position(track: &SeqTrack, t: u64, fixture: &str, positions: &HashMap<String, Position>) -> Option<PanTilt> {
    match &active(track, t)?.kind {
        BlockKind::Position { position_id } => positions.get(position_id)?.values.get(fixture).copied(),
        _ => None,
    }
}

/// Effets lancés par la piste d'effets à l'instant `t`, avec leur amplitude (intensité × fondus).
pub fn effects(track: &SeqTrack, t: u64) -> Vec<(&str, f32)> {
    if track.target != TrackTarget::Effect {
        return vec![];
    }
    track
        .blocks
        .iter()
        .filter(|b| b.covers(t))
        .filter_map(|b| match &b.kind {
            BlockKind::Effect { effect_id } => {
                let dt = t - b.start_ms;
                let fin = if b.fade_in_ms > 0 && dt < b.fade_in_ms as u64 { b.interpolation.shape(dt as f32 / b.fade_in_ms as f32) } else { 1.0 };
                Some((effect_id.as_str(), b.intensity as f32 / 100.0 * fin * fade_out(b, t)))
            }
            _ => None,
        })
        .collect()
}

// ---------- REC Lumière ----------

/// Une passe d'enregistrement terminée : blocs datés sur l'horloge du média.
#[derive(Clone, Debug, PartialEq)]
pub struct RecTake {
    pub id: u32,
    pub start_ms: u64,
    pub end_ms: u64,
    /// Plages réellement parcourues (un saut dans le morceau en ouvre une nouvelle) : seules elles sont écrasées.
    pub spans: Vec<(u64, u64)>,
    pub overwrite: bool,
    pub groups: Vec<String>,
    pub effects: bool,
    pub blocks: Vec<(TrackTarget, Block)>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RecView {
    pub groups: Vec<String>,
    pub effects: bool,
    pub overwrite: bool,
    pub start_ms: Option<u64>,
    pub blocks: usize,
}

#[derive(Clone, Debug)]
struct Open {
    target: TrackTarget,
    start: u64,
    color: Rgb,
    effect: Option<String>,
    /// (ms depuis le début, niveau 0..=100)
    keys: Vec<(u32, u8)>,
}

/// Enregistreur : échantillonne le jeu manuel (pas la sortie fusionnée, sinon la timeline se réenregistrerait).
#[derive(Clone, Debug)]
pub struct Recorder {
    pub groups: Vec<String>,
    pub effects: bool,
    pub overwrite: bool,
    start: Option<u64>,
    span_start: u64,
    spans: Vec<(u64, u64)>,
    last: u64,
    open: HashMap<String, Open>,
    done: Vec<(TrackTarget, Block)>,
    n: u32,
}

/// En dessous, un bloc enregistré est un accident de manipulation.
const MIN_BLOCK_MS: u64 = 40;

impl Recorder {
    pub fn new(groups: Vec<String>, effects: bool, overwrite: bool) -> Self {
        Self { groups, effects, overwrite, start: None, span_start: 0, spans: vec![], last: 0, open: HashMap::new(), done: vec![], n: 0 }
    }

    pub fn view(&self) -> RecView {
        RecView { groups: self.groups.clone(), effects: self.effects, overwrite: self.overwrite, start_ms: self.start, blocks: self.done.len() + self.open.len() }
    }

    fn close(&mut self, key: &str, end: u64) {
        let Some(mut o) = self.open.remove(key) else { return };
        let dur = end.saturating_sub(o.start);
        if dur < MIN_BLOCK_MS {
            return;
        }
        self.n += 1;
        let id = format!("rec-{}", self.n);
        let block = |kind, intensity| Block { id, start_ms: o.start, duration_ms: dur, kind, intensity, fade_in_ms: 0, fade_out_ms: 0, interpolation: luma_model::Interp::Linear, locked: false };
        let b = match o.effect.take() {
            Some(effect_id) => block(BlockKind::Effect { effect_id }, 100),
            None => {
                let level = o.keys.last().map_or(0, |k| k.1);
                if o.keys.iter().all(|k| k.1 == level) {
                    block(BlockKind::Color { color: o.color }, level)
                } else {
                    o.keys.retain(|k| (k.0 as u64) <= dur);
                    o.keys.push((dur as u32, level)); // tenu jusqu'à la fin du bloc
                    block(BlockKind::Recorded { color: o.color, keyframes: o.keys }, 100)
                }
            }
        };
        self.done.push((o.target, b));
    }

    fn close_all(&mut self, end: u64) {
        let keys: Vec<String> = self.open.keys().cloned().collect();
        for k in keys {
            self.close(&k, end);
        }
    }

    /// Un échantillon à l'instant média `t` : niveau (0..=100) et couleur de chaque groupe armé,
    /// identifiants des effets lancés.
    pub fn sample(&mut self, t: u64, groups: &dyn Fn(&str) -> (u8, Rgb), effects: &[String]) {
        // Retour en arrière ou saut : les blocs ouverts se ferment à la dernière date connue.
        if self.start.is_some() && (t < self.last || t > self.last + 2000) {
            self.close_all(self.last);
            self.spans.push((self.span_start, self.last));
            self.span_start = t;
        }
        if self.start.is_none() {
            self.start = Some(t);
            self.span_start = t;
        }
        for g in self.groups.clone() {
            let (level, color) = groups(&g);
            let same = self.open.get(&g).is_some_and(|o| o.color == color);
            if level == 0 || !same {
                self.close(&g, t);
            }
            if level > 0 {
                let o = self.open.entry(g.clone()).or_insert_with(|| Open { target: TrackTarget::Group { group_id: g.clone() }, start: t, color, effect: None, keys: vec![] });
                let dt = (t - o.start) as u32;
                if o.keys.last().is_none_or(|k| k.1 != level) {
                    o.keys.push((dt, level));
                }
            }
        }
        if self.effects {
            let gone: Vec<String> = self.open.iter().filter(|(_, o)| o.effect.as_ref().is_some_and(|e| !effects.contains(e))).map(|(k, _)| k.clone()).collect();
            for k in gone {
                self.close(&k, t);
            }
            for e in effects {
                let key = format!("fx:{e}");
                self.open.entry(key).or_insert_with(|| Open { target: TrackTarget::Effect, start: t, color: Rgb::BLACK, effect: Some(e.clone()), keys: vec![] });
            }
        }
        self.last = t;
    }

    pub fn finish(mut self, id: u32) -> RecTake {
        let end = self.last;
        self.close_all(end);
        if self.start.is_some() {
            self.spans.push((self.span_start, end));
        }
        let start_ms = self.spans.iter().map(|s| s.0).min().unwrap_or(end);
        let end_ms = self.spans.iter().map(|s| s.1).max().unwrap_or(end);
        RecTake { id, start_ms, end_ms, spans: self.spans, overwrite: self.overwrite, groups: self.groups, effects: self.effects, blocks: self.done }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use luma_model::{Interp, MemValue};

    const RED: Rgb = Rgb::new(255, 0, 0);
    const BLUE: Rgb = Rgb::new(0, 0, 255);

    fn b(id: &str, start: u64, dur: u64, kind: BlockKind) -> Block {
        Block { id: id.into(), start_ms: start, duration_ms: dur, kind, intensity: 100, fade_in_ms: 0, fade_out_ms: 0, interpolation: Interp::Linear, locked: false }
    }

    fn track(blocks: Vec<Block>) -> SeqTrack {
        SeqTrack { id: "t".into(), target: TrackTarget::Group { group_id: "g".into() }, blocks }
    }

    fn none(_: &str) -> Option<Memory> {
        None
    }

    #[test]
    fn gaps_are_transparent_and_latest_block_wins() {
        let t = track(vec![b("a", 0, 1000, BlockKind::Color { color: RED }), b("c", 500, 1000, BlockKind::Color { color: BLUE })]);
        assert_eq!(look(&t, 200, "f", &none).unwrap().color, Some(RED));
        assert_eq!(look(&t, 700, "f", &none).unwrap().color, Some(BLUE), "le bloc commencé le plus tard l'emporte");
        assert_eq!(look(&t, 1500, "f", &none), None, "hors des blocs : rien d'imposé");
    }

    #[test]
    fn fade_restarts_from_reached_state() {
        // Rouge à 100 %, puis bleu à 50 % avec 1 s de fondu : le fondu part du rouge plein.
        let mut blue = b("b", 1000, 2000, BlockKind::Color { color: BLUE });
        blue.intensity = 50;
        blue.fade_in_ms = 1000;
        let t = track(vec![b("a", 0, 1000, BlockKind::Color { color: RED }), blue]);
        let mid = look(&t, 1500, "f", &none).unwrap();
        assert!((mid.level.unwrap() - 0.75).abs() < 0.01, "à mi-fondu : entre 100 % et 50 % : {:?}", mid.level);
        assert_eq!(mid.color, Some(Rgb::new(128, 0, 128)));
        // Sans bloc avant : le fondu part du noir.
        let mut solo = b("s", 0, 1000, BlockKind::Color { color: RED });
        solo.fade_in_ms = 1000;
        solo.interpolation = Interp::Smooth;
        let lv = look(&track(vec![solo]), 250, "f", &none).unwrap().level.unwrap();
        assert!((lv - 0.15625).abs() < 0.001, "lissé à 25 % : {lv}");
    }

    #[test]
    fn fade_out_black_bicolor_recorded_and_memory() {
        let mut c = b("c", 0, 1000, BlockKind::Color { color: RED });
        c.fade_out_ms = 500;
        assert!((look(&track(vec![c]), 750, "f", &none).unwrap().level.unwrap() - 0.5).abs() < 0.01);
        assert_eq!(look(&track(vec![b("n", 0, 10, BlockKind::Black)]), 5, "f", &none), Some(Look { level: Some(0.0), color: None }));
        let bi = b("bi", 0, 1000, BlockKind::Bicolor { color1: RED, color2: BLUE });
        assert_eq!(look(&track(vec![bi]), 500, "f", &none).unwrap().color, Some(Rgb::new(128, 0, 128)));
        let rec = b("r", 0, 1000, BlockKind::Recorded { color: RED, keyframes: vec![(0, 0), (1000, 100)] });
        assert!((look(&track(vec![rec]), 250, "f", &none).unwrap().level.unwrap() - 0.25).abs() < 0.01);
        let mem = Memory {
            id: "m".into(),
            page: 1,
            col: 7,
            row: 1,
            name: "M".into(),
            fade_ms: 0,
            behavior: luma_model::MemBehavior::Toggle,
            pad_color: None,
            values: [("f".to_string(), MemValue { color: Some(BLUE), level: None })].into(),
        };
        let lookup = |id: &str| (id == "m").then(|| mem.clone());
        let t = track(vec![b("m1", 0, 1000, BlockKind::Memory { memory_id: "m".into() })]);
        assert_eq!(look(&t, 10, "f", &lookup), Some(Look { level: None, color: Some(BLUE) }), "mémoire partielle : couleur seule");
        assert_eq!(look(&t, 10, "autre", &lookup), None, "projecteur absent de la mémoire : transparent");
    }

    #[test]
    fn recorder_turns_live_play_into_blocks() {
        let mut r = Recorder::new(vec!["g".into()], true, true);
        let play = |l: u8, c: Rgb| move |_: &str| (l, c);
        r.sample(1000, &play(0, RED), &[]);
        r.sample(1100, &play(80, RED), &["fx1".into()]);
        r.sample(1600, &play(80, RED), &["fx1".into()]);
        r.sample(2100, &play(80, BLUE), &[]); // changement de couleur : nouveau bloc ; effet arrêté
        r.sample(2600, &play(40, BLUE), &[]); // le fader descend : point de niveau
        r.sample(3100, &play(0, BLUE), &[]);
        let take = r.finish(1);
        assert_eq!((take.start_ms, take.end_ms, take.spans.clone()), (1000, 3100, vec![(1000, 3100)]));
        let groups: Vec<&Block> = take.blocks.iter().filter(|(t, _)| *t != TrackTarget::Effect).map(|(_, b)| b).collect();
        assert_eq!(groups.len(), 2);
        assert_eq!((groups[0].start_ms, groups[0].duration_ms, groups[0].intensity), (1100, 1000, 80));
        assert_eq!(groups[0].kind, BlockKind::Color { color: RED });
        assert_eq!((groups[1].start_ms, groups[1].duration_ms), (2100, 1000));
        assert_eq!(groups[1].kind, BlockKind::Recorded { color: BLUE, keyframes: vec![(0, 80), (500, 40), (1000, 40)] });
        let fx: Vec<&Block> = take.blocks.iter().filter(|(t, _)| *t == TrackTarget::Effect).map(|(_, b)| b).collect();
        assert_eq!((fx[0].start_ms, fx[0].duration_ms), (1100, 1000));
        assert_eq!(fx[0].kind, BlockKind::Effect { effect_id: "fx1".into() });

        // Saut en avant pendant la passe : deux plages, la zone sautée n'est pas « enregistrée ».
        let mut r = Recorder::new(vec!["g".into()], false, true);
        r.sample(1000, &play(0, RED), &[]);
        r.sample(1500, &play(0, RED), &[]);
        r.sample(9000, &play(0, RED), &[]);
        r.sample(9500, &play(0, RED), &[]);
        assert_eq!(r.finish(2).spans, vec![(1000, 1500), (9000, 9500)]);
    }
}
