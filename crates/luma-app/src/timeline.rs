//! Timeline côté application (fonctions pures, testées) : fusion d'une passe REC dans la séquence,
//! import/export `.lumaseq`, génération automatique d'une première séquence à partir de l'analyse audio.

use luma_audio::analysis::Analysis;
use luma_engine::timeline::RecTake;
use luma_model::{Block, BlockKind, Effect, Interp, MusicState, Patch, Rgb, SeqTrack, Sequence, TrackTarget};
use luma_store::new_id;
use serde::{Deserialize, Serialize};

pub const SEQ_EXTENSION: &str = "lumaseq";
pub const DEFAULT_BLOCK_MS: u32 = 2000;

pub fn empty(item_id: &str) -> Sequence {
    Sequence { id: new_id("seq"), item_id: item_id.into(), default_block_ms: DEFAULT_BLOCK_MS, tracks: vec![] }
}

/// Partie [from, to[ d'un bloc (fondus et points d'enregistrement recalés), ou rien si elle est vide.
pub fn trim(b: &Block, from: u64, to: u64) -> Option<Block> {
    let (s, e) = (b.start_ms.max(from), b.end_ms().min(to));
    if e <= s {
        return None;
    }
    let mut out = b.clone();
    out.start_ms = s;
    out.duration_ms = e - s;
    if let BlockKind::Recorded { keyframes, .. } = &mut out.kind {
        let shift = (s - b.start_ms) as u32;
        // Niveau au point de coupe : interpolation des points voisins.
        let before = keyframes.iter().rev().find(|k| k.0 <= shift).copied();
        let after = keyframes.iter().find(|k| k.0 >= shift).copied();
        let at_cut = match (before, after) {
            (Some(a), Some(b)) if b.0 > a.0 => (a.1 as f32 + (b.1 as f32 - a.1 as f32) * (shift - a.0) as f32 / (b.0 - a.0) as f32).round() as u8,
            (Some(a), _) => a.1,
            (_, Some(b)) => b.1,
            _ => 0,
        };
        let dur = (e - s) as u32;
        let mut k: Vec<(u32, u8)> = vec![(0, at_cut)];
        k.extend(keyframes.iter().filter(|k| k.0 > shift && k.0 - shift <= dur).map(|k| (k.0 - shift, k.1)));
        *keyframes = k;
    }
    if s > b.start_ms {
        out.fade_in_ms = 0; // le début d'origine a disparu
    }
    if e < b.end_ms() {
        out.fade_out_ms = 0;
    }
    out.fade_in_ms = out.fade_in_ms.min(out.duration_ms as u32);
    out.fade_out_ms = out.fade_out_ms.min(out.duration_ms as u32 - out.fade_in_ms);
    Some(out)
}

fn track_for<'a>(s: &'a mut Sequence, target: &TrackTarget) -> &'a mut SeqTrack {
    if let Some(i) = s.tracks.iter().position(|t| &t.target == target) {
        return &mut s.tracks[i];
    }
    s.tracks.push(SeqTrack { id: new_id("trk"), target: target.clone(), blocks: vec![] });
    s.tracks.last_mut().expect("piste ajoutée")
}

/// Ajoute une passe REC à la séquence. « Écraser » vide d'abord la plage enregistrée sur les pistes
/// armées (les blocs verrouillés sont gardés) ; « ajouter » superpose.
pub fn merge_take(seq: Option<Sequence>, item_id: &str, take: &RecTake) -> Result<Sequence, String> {
    let mut s = seq.unwrap_or_else(|| empty(item_id));
    let mut armed: Vec<TrackTarget> = take.groups.iter().map(|g| TrackTarget::Group { group_id: g.clone() }).collect();
    if take.effects {
        armed.push(TrackTarget::Effect);
    }
    for target in &armed {
        let t = track_for(&mut s, target);
        if take.overwrite {
            // Seules les plages réellement parcourues pendant la passe sont vidées.
            for &(from, to) in &take.spans {
                let to = to.max(from + 1);
                let mut kept = vec![];
                for b in t.blocks.drain(..) {
                    if b.locked || b.end_ms() <= from || b.start_ms >= to {
                        kept.push(b);
                        continue;
                    }
                    kept.extend(trim(&b, 0, from));
                    if let Some(mut right) = trim(&b, to, u64::MAX) {
                        right.id = new_id("blk");
                        kept.push(right);
                    }
                }
                t.blocks = kept;
            }
        }
    }
    for (target, b) in &take.blocks {
        let t = track_for(&mut s, target);
        t.blocks.push(Block { id: new_id("blk"), ..b.clone() });
    }
    for t in &mut s.tracks {
        t.blocks.sort_by_key(|b| b.start_ms);
    }
    s.check()?;
    Ok(s)
}

/// Fichier `.lumaseq` (JSON) : une séquence, partageable entre shows.
#[derive(Serialize, Deserialize)]
struct SeqFile {
    format: String,
    version: u32,
    sequence: Sequence,
}

pub fn export_json(seq: &Sequence) -> Result<String, String> {
    serde_json::to_string_pretty(&SeqFile { format: SEQ_EXTENSION.into(), version: 1, sequence: seq.clone() }).map_err(|e| e.to_string())
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Imported {
    pub sequence: Sequence,
    /// Pistes et blocs écartés : groupe, projecteur, mémoire, position ou effet absents de ce show.
    pub dropped: usize,
}

/// Lit un `.lumaseq` venu d'ailleurs : tout est revérifié, les références absentes du show sont écartées,
/// et chaque identifiant est renouvelé (pas de collision avec le show qui l'accueille).
pub fn import_json(raw: &str, item_id: &str, patch: &Patch, memories: &[String], positions: &[String], effects: &[Effect]) -> Result<Imported, String> {
    let file: SeqFile = serde_json::from_str(raw).map_err(|e| format!("fichier de séquence illisible : {e}"))?;
    if file.format != SEQ_EXTENSION || file.version != 1 {
        return Err("ce fichier n'est pas une séquence Luma (format inconnu)".into());
    }
    let mut seq = file.sequence;
    seq.check()?;
    let mut dropped = 0;
    seq.tracks.retain(|t| {
        let ok = match &t.target {
            TrackTarget::Group { group_id } => patch.groups.iter().any(|g| &g.id == group_id),
            TrackTarget::Fixture { fixture_id } => patch.fixtures.iter().any(|f| &f.id == fixture_id),
            TrackTarget::Effect => true,
        };
        if !ok {
            dropped += 1;
        }
        ok
    });
    for t in &mut seq.tracks {
        t.id = new_id("trk");
        t.blocks.retain(|b| {
            let ok = match &b.kind {
                BlockKind::Memory { memory_id } => memories.contains(memory_id),
                BlockKind::Position { position_id } => positions.contains(position_id),
                BlockKind::Effect { effect_id } => effects.iter().any(|e| &e.id == effect_id),
                _ => true,
            };
            if !ok {
                dropped += 1;
            }
            ok
        });
        for b in &mut t.blocks {
            b.id = new_id("blk");
        }
    }
    seq.id = new_id("seq");
    seq.item_id = item_id.into();
    seq.check()?;
    Ok(Imported { sequence: seq, dropped })
}

/// Options de la génération automatique.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct GenOptions {
    /// Arc-en-ciel ; sinon couleurs dominantes (palette IA du show).
    pub rainbow: bool,
    pub groups: Vec<String>,
    /// Ajoute des effets sur les drops et les pics (stroboscope, chenillard) s'ils existent.
    pub effects: bool,
}

const RAINBOW: [Rgb; 8] = [
    Rgb::new(255, 0, 0),
    Rgb::new(255, 96, 0),
    Rgb::new(255, 200, 0),
    Rgb::new(0, 255, 0),
    Rgb::new(0, 200, 255),
    Rgb::new(0, 64, 255),
    Rgb::new(160, 0, 255),
    Rgb::new(255, 0, 140),
];

fn new_block(start: u64, end: u64, kind: BlockKind, intensity: u8, fade_in: u32, interpolation: Interp) -> Block {
    Block { id: new_id("blk"), start_ms: start, duration_ms: end - start, kind, intensity, fade_in_ms: fade_in.min((end - start) as u32), fade_out_ms: 0, interpolation, locked: false }
}

/// Première séquence générée par règles : un bloc par mesure (4 temps) et par groupe ; intensité,
/// fondus et rythme des changements de couleur suivent l'état musical de la section.
pub fn generate(item_id: &str, a: &Analysis, opts: &GenOptions, palette: &[Rgb], effects: &[Effect]) -> Result<Sequence, String> {
    if opts.groups.is_empty() {
        return Err("choisissez au moins un groupe".into());
    }
    if a.duration_ms < 1000 {
        return Err("morceau trop court pour générer une séquence".into());
    }
    let colors: Vec<Rgb> = if opts.rainbow || palette.is_empty() { RAINBOW.to_vec() } else { palette.to_vec() };
    // Mesures : 4 temps détectés, sinon une grille fixe de 2 s.
    let mut bars: Vec<u64> = if a.beats_ms.len() >= 8 { a.beats_ms.iter().step_by(4).copied().filter(|&b| b < a.duration_ms).collect() } else { (0..a.duration_ms).step_by(2000).collect() };
    if bars.first().is_none_or(|&b| b > 0) {
        bars.insert(0, 0);
    }
    bars.push(a.duration_ms);
    let beat_len = a.beats_ms.windows(2).next().map_or(500, |w| w[1].saturating_sub(w[0]).max(1));
    let mut s = empty(item_id);
    let mut fx_blocks: Vec<Block> = vec![];
    let find_fx = |words: &[&str]| effects.iter().find(|e| words.iter().any(|w| e.name.to_lowercase().contains(w))).map(|e| e.id.clone());
    let (strobe, chase) = (find_fx(&["strob"]), find_fx(&["chenill", "chase"]));
    for (gi, g) in opts.groups.iter().enumerate() {
        let mut blocks: Vec<Block> = vec![];
        let mut step = 0usize;
        for (bi, w) in bars.windows(2).enumerate() {
            let (start, end) = (w[0], w[1]);
            if end <= start {
                continue;
            }
            let state = a.state_at(start);
            // Changement de couleur toutes les 4 mesures au calme, 2 sur le beat, à chaque mesure au pic.
            let every = match state {
                MusicState::Calm => 4,
                MusicState::Beat | MusicState::Rise => 2,
                MusicState::Drop | MusicState::Peak => 1,
            };
            if bi % every == 0 {
                step += 1;
            }
            let c = colors[(step + gi) % colors.len()];
            let c2 = colors[(step + gi + 1) % colors.len()];
            let first_of_drop = state == MusicState::Drop && (bi == 0 || a.state_at(bars[bi - 1]) != MusicState::Drop);
            let b = match state {
                MusicState::Calm => new_block(start, end, BlockKind::Color { color: c }, 40, 1000, Interp::Smooth),
                MusicState::Beat => new_block(start, end, BlockKind::Color { color: c }, 80, 0, Interp::Step),
                MusicState::Rise => {
                    // L'intensité monte de 50 % à 100 % sur la section.
                    let sec_end = a.sections.iter().find(|x| x.start_ms > start).map_or(a.duration_ms, |x| x.start_ms);
                    let sec_start = a.sections.iter().rev().find(|x| x.start_ms <= start).map_or(0, |x| x.start_ms);
                    let k = (start - sec_start) as f32 / (sec_end - sec_start).max(1) as f32;
                    new_block(start, end, BlockKind::Color { color: c }, (50.0 + 50.0 * k).round() as u8, ((end - start) / 2) as u32, Interp::Linear)
                }
                MusicState::Drop if first_of_drop => new_block(start, end, BlockKind::Color { color: Rgb::WHITE }, 100, 0, Interp::Step),
                MusicState::Drop => new_block(start, end, BlockKind::Color { color: c }, 100, 0, Interp::Step),
                MusicState::Peak if gi % 2 == 1 => new_block(start, end, BlockKind::Bicolor { color1: c, color2: c2 }, 100, 0, Interp::Linear),
                MusicState::Peak => new_block(start, end, BlockKind::Color { color: c }, 100, 0, Interp::Step),
            };
            // Un temps de noir juste avant le drop : le contraste fait le drop.
            if first_of_drop
                && let Some(prev) = blocks.last_mut()
                && prev.end_ms() == start
                && prev.duration_ms > 1
            {
                let beat = beat_len.min(prev.duration_ms / 2).max(1);
                prev.duration_ms -= beat;
                prev.fade_in_ms = prev.fade_in_ms.min(prev.duration_ms as u32);
                blocks.push(new_block(start - beat, start, BlockKind::Black, 100, 0, Interp::Step));
            }
            if gi == 0 && opts.effects {
                let fx = if first_of_drop { strobe.clone() } else if state == MusicState::Peak { chase.clone() } else { None };
                if let Some(effect_id) = fx {
                    fx_blocks.push(new_block(start, end, BlockKind::Effect { effect_id }, 100, 0, Interp::Step));
                }
            }
            blocks.push(b);
        }
        s.tracks.push(SeqTrack { id: new_id("trk"), target: TrackTarget::Group { group_id: g.clone() }, blocks });
    }
    if !fx_blocks.is_empty() {
        s.tracks.push(SeqTrack { id: new_id("trk"), target: TrackTarget::Effect, blocks: fx_blocks });
    }
    s.check()?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use luma_audio::analysis::Section;

    const RED: Rgb = Rgb::new(255, 0, 0);

    fn blk(id: &str, start: u64, dur: u64) -> Block {
        Block { id: id.into(), start_ms: start, duration_ms: dur, kind: BlockKind::Color { color: RED }, intensity: 100, fade_in_ms: 0, fade_out_ms: 0, interpolation: Interp::Linear, locked: false }
    }

    fn take(overwrite: bool, blocks: Vec<Block>) -> RecTake {
        RecTake { id: 1, start_ms: 1000, end_ms: 3000, spans: vec![(1000, 3000)], overwrite, groups: vec!["grp-A".into()], effects: false, blocks: blocks.into_iter().map(|b| (TrackTarget::Group { group_id: "grp-A".into() }, b)).collect() }
    }

    fn seq_with(blocks: Vec<Block>) -> Sequence {
        Sequence { id: "s".into(), item_id: "m".into(), default_block_ms: 2000, tracks: vec![SeqTrack { id: "t".into(), target: TrackTarget::Group { group_id: "grp-A".into() }, blocks }] }
    }

    #[test]
    fn overwrite_clears_the_recorded_range_but_keeps_locked_blocks() {
        let mut locked = blk("l", 1500, 200);
        locked.locked = true;
        let before = seq_with(vec![blk("a", 0, 4000), locked]);
        let s = merge_take(Some(before.clone()), "m", &take(true, vec![blk("rec-1", 1200, 1000)])).unwrap();
        let mut spans: Vec<(u64, u64)> = s.tracks[0].blocks.iter().map(|b| (b.start_ms, b.end_ms())).collect();
        spans.sort();
        assert_eq!(spans, vec![(0, 1000), (1200, 2200), (1500, 1700), (3000, 4000)], "coupé autour de la passe, verrou gardé");
        let s = merge_take(Some(before), "m", &take(false, vec![blk("rec-1", 1200, 1000)])).unwrap();
        assert_eq!(s.tracks[0].blocks.len(), 3, "ajouter : rien n'est effacé");
        let fresh = merge_take(None, "m", &take(true, vec![blk("rec-1", 1200, 1000)])).unwrap();
        assert_eq!(fresh.tracks.len(), 1, "piste créée pour le groupe armé");
    }

    #[test]
    fn trim_recalibrates_recorded_keyframes() {
        let mut b = blk("r", 0, 1000);
        b.kind = BlockKind::Recorded { color: RED, keyframes: vec![(0, 0), (1000, 100)] };
        let right = trim(&b, 500, u64::MAX).unwrap();
        assert_eq!((right.start_ms, right.duration_ms), (500, 500));
        assert_eq!(right.kind, BlockKind::Recorded { color: RED, keyframes: vec![(0, 50), (500, 100)] });
    }

    #[test]
    fn import_drops_unknown_references_and_renews_ids() {
        let mut patch = Patch { groups: luma_model::default_groups(), ..Default::default() };
        patch.groups.truncate(2);
        let mut s = seq_with(vec![blk("a", 0, 1000), Block { kind: BlockKind::Memory { memory_id: "absente".into() }, ..blk("m", 1000, 500) }]);
        s.tracks.push(SeqTrack { id: "t2".into(), target: TrackTarget::Group { group_id: "grp-F".into() }, blocks: vec![blk("b", 0, 10)] });
        let raw = export_json(&s).unwrap();
        let got = import_json(&raw, "autre-media", &patch, &[], &[], &[]).unwrap();
        assert_eq!(got.dropped, 2, "piste du groupe F et bloc mémoire absent");
        assert_eq!(got.sequence.item_id, "autre-media");
        assert_eq!(got.sequence.tracks.len(), 1);
        assert_ne!(got.sequence.tracks[0].blocks[0].id, "a");
        assert!(import_json("{}", "m", &patch, &[], &[], &[]).is_err());
        let mut bad = s.clone();
        bad.tracks[0].blocks[0].fade_in_ms = 5000;
        assert!(import_json(&export_json(&bad).unwrap(), "m", &patch, &[], &[], &[]).is_err(), "fondus plus longs que le bloc : refusé");
    }

    #[test]
    fn generation_follows_bars_and_sections() {
        let beats: Vec<u64> = (0..64).map(|i| i * 500).collect();
        let a = Analysis {
            duration_ms: 32_000,
            hop_ms: 11.6,
            frame_ms: 46.4,
            bpm: Some(120.0),
            beats_ms: beats,
            sections: vec![
                Section { start_ms: 0, state: MusicState::Calm },
                Section { start_ms: 8000, state: MusicState::Rise },
                Section { start_ms: 16_000, state: MusicState::Drop },
                Section { start_ms: 20_000, state: MusicState::Peak },
            ],
            waveform: vec![],
            frames: vec![],
        };
        let strobe = Effect { id: "fx-s".into(), name: "Stroboscope".into(), layers: vec![], factory: true };
        let opts = GenOptions { rainbow: true, groups: vec!["grp-A".into(), "grp-B".into()], effects: true };
        let s = generate("m", &a, &opts, &[], &[strobe]).unwrap();
        assert_eq!(s.tracks.len(), 3, "deux groupes et la piste d'effets");
        let a_track = &s.tracks[0].blocks;
        for w in a_track.windows(2) {
            assert!(w[0].end_ms() <= w[1].start_ms, "aucun chevauchement : {:?} {:?}", w[0], w[1]);
        }
        let at = |t: u64| a_track.iter().find(|b| b.covers(t)).unwrap();
        assert_eq!(at(1000).intensity, 40, "calme : 40 %");
        assert_eq!(at(16_100).kind, BlockKind::Color { color: Rgb::WHITE }, "drop : plein feu blanc");
        assert_eq!(at(15_800).kind, BlockKind::Black, "un temps de noir avant le drop");
        assert_eq!(s.tracks[2].blocks[0].start_ms, 16_000, "stroboscope sur le drop");
        assert!(generate("m", &a, &GenOptions { groups: vec![], ..opts }, &[], &[]).is_err());
    }
}
