//! Colour emoji drawn over egui text.
//!
//! egui only draws single-colour font glyphs. After the frame is laid out, [`ColorEmoji::paint`]
//! finds emoji in every text shape, hides their monochrome glyphs and paints the matching
//! Twemoji image in the same place. The text itself is unchanged, so wrapping, selection and
//! copy keep working.

use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use egui::epaint::{Galley, Shape, TextShape};
use egui::{Color32, LayerId, Pos2, Rect, TextureHandle, TextureId, TextureOptions};

/// Twemoji 72x72 PNGs, built by `scripts/build_twemoji_pack.py`.
const PACK: &[u8] = include_bytes!("../assets/emoji/twemoji72.pack");
const PACK_MAGIC: &[u8] = b"TWEMOJI1";
const VS16: char = '\u{fe0f}';
/// Image side relative to the font row height; about 1.15 em for the bundled fonts.
const IMAGE_SCALE: f32 = 0.92;

struct EmojiIndex {
    images: HashMap<&'static str, &'static [u8]>,
    /// First characters of non-keycap emoji keys, to skip plain text & digits quickly.
    starts: HashSet<char>,
    /// True when the pack includes ASCII keycap sequences ending in U+20E3.
    has_keycaps: bool,
    /// Longest key, in characters (U+FE0F excluded).
    max_chars: usize,
}

const KEYCAP_MARK: char = '\u{20e3}';
const MAX_EMOJI_TEXTURES: usize = 320;
const MAX_PATCHED_GALLEY_CACHE: usize = 256;

fn is_keycap_leader(c: char) -> bool {
    matches!(c, '0'..='9' | '#' | '*')
}

fn has_keycap_at(chars: &[char], idx: usize) -> bool {
    if !is_keycap_leader(chars[idx]) {
        return false;
    }
    chars.get(idx + 1) == Some(&KEYCAP_MARK)
        || (chars.get(idx + 1) == Some(&VS16) && chars.get(idx + 2) == Some(&KEYCAP_MARK))
}

fn index() -> &'static EmojiIndex {
    static INDEX: OnceLock<EmojiIndex> = OnceLock::new();
    INDEX.get_or_init(|| {
        parse_pack(PACK).unwrap_or_else(|| EmojiIndex {
            images: HashMap::new(),
            starts: HashSet::new(),
            has_keycaps: false,
            max_chars: 0,
        })
    })
}

fn parse_pack(pack: &'static [u8]) -> Option<EmojiIndex> {
    let rest = pack.strip_prefix(PACK_MAGIC)?;
    let read_u32 = |b: &[u8], at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
    };
    let count = read_u32(rest, 0)? as usize;
    let mut at = 4;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let len = *rest.get(at)? as usize;
        let key = std::str::from_utf8(rest.get(at + 1..at + 1 + len)?).ok()?;
        at += 1 + len;
        let offset = read_u32(rest, at)? as usize;
        let size = read_u32(rest, at + 4)? as usize;
        at += 8;
        entries.push((key, offset, size));
    }
    let data = rest.get(at..)?;
    let mut index = EmojiIndex {
        images: HashMap::with_capacity(count),
        starts: HashSet::new(),
        has_keycaps: false,
        max_chars: 0,
    };
    for (key, offset, size) in entries {
        let png = data.get(offset..offset + size)?;
        if let Some(first) = key.chars().next() {
            if is_keycap_leader(first) && key.contains(KEYCAP_MARK) {
                index.has_keycaps = true;
            } else {
                index.starts.insert(first);
            }
        }
        index.max_chars = index.max_chars.max(key.chars().count());
        index.images.insert(key, png);
    }
    Some(index)
}

/// An emoji sequence in a run of characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EmojiSpan {
    start: usize,
    len: usize,
    key: &'static str,
}

/// Characters that read as text unless U+FE0F asks for emoji: Latin-1 (©, ®) and
/// U+2000..U+25FF (punctuation, arrows, maths, geometric shapes, including egui's `◻`).
fn text_by_default(c: char) -> bool {
    (c as u32) < 0x2000 || (0x2000..=0x25FF).contains(&(c as u32))
}

/// Find emoji sequences in `chars`, longest match first. U+FE0F is ignored when matching and
/// consumed as part of the sequence it follows.
fn find_emoji(index: &EmojiIndex, chars: &[char], has_keycap: bool) -> Vec<EmojiSpan> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let hit_leader = if is_keycap_leader(c) {
            has_keycap && has_keycap_at(chars, i)
        } else {
            index.starts.contains(&c)
        };
        if !hit_leader {
            i += 1;
            continue;
        }
        let mut key = String::new();
        let mut key_chars = 0;
        let mut best: Option<EmojiSpan> = None;
        for (j, &ch) in chars.iter().enumerate().skip(i) {
            if ch != VS16 {
                key_chars += 1;
                if key_chars > index.max_chars {
                    break;
                }
                key.push(ch);
            }
            if let Some((&k, _)) = index.images.get_key_value(key.as_str()) {
                best = Some(EmojiSpan {
                    start: i,
                    len: j + 1 - i,
                    key: k,
                });
            }
        }
        match best {
            Some(span) if span.len == 1 && text_by_default(c) => i += 1,
            Some(span) => {
                spans.push(span);
                i += span.len;
            }
            None => i += 1,
        }
    }
    spans
}

/// One emoji to paint: where, and which glyphs of the galley to hide.
#[derive(Clone)]
struct Placement {
    row: usize,
    glyphs: std::ops::Range<usize>,
    key: &'static str,
}

struct TextHit {
    layer: LayerId,
    shape: usize,
    clip: Rect,
    placements: Vec<Placement>,
    cached_patched: Option<Arc<Galley>>,
}

fn galley_placements(index: &EmojiIndex, galley: &Galley) -> Vec<Placement> {
    let text = galley.job.text.as_str();
    let has_keycap = index.has_keycaps && text.contains(KEYCAP_MARK);
    if !has_keycap && (text.is_ascii() || !text.chars().any(|c| index.starts.contains(&c))) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (row_idx, row) in galley.rows.iter().enumerate() {
        let chars: Vec<char> = row.glyphs.iter().map(|g| g.chr).collect();
        for span in find_emoji(index, &chars, has_keycap) {
            out.push(Placement {
                row: row_idx,
                glyphs: span.start..span.start + span.len,
                key: span.key,
            });
        }
    }
    out
}

/// Collapse the quads of `glyphs` so the monochrome glyphs draw nothing.
fn hide_glyphs(galley: &mut Galley, row: usize, glyphs: std::ops::Range<usize>) {
    let Some(row) = galley.rows.get_mut(row) else {
        return;
    };
    // Each visible glyph adds one quad (4 vertices) to the row mesh, in glyph order
    // (`epaint::text::text_layout::tessellate_glyphs`); invisible glyphs add none.
    let mut vertex = row.visuals.glyph_vertex_range.start;
    for (i, glyph) in row.glyphs.iter().enumerate() {
        if glyph.uv_rect.is_nothing() {
            continue;
        }
        if glyphs.contains(&i) {
            if let Some(quad) = row.visuals.mesh.vertices.get_mut(vertex..vertex + 4) {
                let anchor = quad[0].pos;
                for v in quad {
                    v.pos = anchor;
                }
            }
        }
        vertex += 4;
    }
}

fn image_rect(galley: &Galley, origin: Pos2, placement: &Placement) -> Option<Rect> {
    let row = galley.rows.get(placement.row)?;
    let glyphs = row.glyphs.get(placement.glyphs.clone())?;
    let first = glyphs.first()?;
    let span = glyphs
        .iter()
        .map(|g| g.logical_rect())
        .reduce(|a, b| a.union(b))?;
    let side = first.font_height * IMAGE_SCALE;
    Some(Rect::from_center_size(span.center(), egui::vec2(side, side)).translate(origin.to_vec2()))
}

struct PatchedGalleyEntry {
    weak_orig: std::sync::Weak<Galley>,
    patched: Option<Arc<Galley>>,
    placements: Vec<Placement>,
    last_pass: u64,
}

#[derive(Default)]
pub(super) struct ColorEmoji {
    /// Bounded LRU of decoded emoji GPU textures: `(last_used_pass, Option<TextureHandle>)`.
    textures: HashMap<&'static str, (u64, Option<TextureHandle>)>,
    /// Bounded cache of scanned & glyph-hidden galleys keyed by original `Arc::as_ptr`.
    patched_cache: HashMap<usize, PatchedGalleyEntry>,
    /// Monotonic frame counter for LRU eviction.
    pass_counter: u64,
    /// Off-UI PNG decoder channel + deduplication set.
    decode_tx: Option<std::sync::mpsc::Sender<&'static str>>,
    decode_rx: Option<std::sync::mpsc::Receiver<(&'static str, Option<egui::ColorImage>)>>,
    in_flight: HashSet<&'static str>,
}

impl ColorEmoji {
    fn ensure_decoder(&mut self, ctx: &egui::Context) {
        if self.decode_tx.is_some() {
            return;
        }
        let (req_tx, req_rx) = std::sync::mpsc::channel::<&'static str>();
        let (res_tx, res_rx) =
            std::sync::mpsc::channel::<(&'static str, Option<egui::ColorImage>)>();
        let ctx_bg = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("zalo-emoji".into())
            .spawn(move || {
                let idx = index();
                while let Ok(key) = req_rx.recv() {
                    let decoded = idx
                        .images
                        .get(key)
                        .and_then(|png| image::load_from_memory(png).ok())
                        .map(|img| {
                            let rgba = img.into_rgba8();
                            let (w, h) = rgba.dimensions();
                            egui::ColorImage::from_rgba_unmultiplied(
                                [w as usize, h as usize],
                                rgba.as_raw(),
                            )
                        });
                    if res_tx.send((key, decoded)).is_err() {
                        break;
                    }
                    ctx_bg.request_repaint();
                }
            });
        self.decode_tx = Some(req_tx);
        self.decode_rx = Some(res_rx);
    }

    fn drain_decoded(&mut self, ctx: &egui::Context) {
        let Some(ref rx) = self.decode_rx else {
            return;
        };
        let mut uploaded = false;
        while let Ok((key, img_opt)) = rx.try_recv() {
            self.in_flight.remove(key);
            let handle = img_opt.map(|img| {
                let options =
                    TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
                ctx.load_texture(format!("twemoji_{key}"), img, options)
            });
            self.textures.insert(key, (self.pass_counter, handle));
            uploaded = true;
        }
        if uploaded && self.textures.len() > MAX_EMOJI_TEXTURES {
            self.evict_excess_textures();
        }
    }

    fn evict_excess_textures(&mut self) {
        let mut live: Vec<(&'static str, u64)> = self
            .textures
            .iter()
            .filter_map(|(&k, (stamp, handle))| handle.as_ref().map(|_| (k, *stamp)))
            .collect();
        if live.len() <= MAX_EMOJI_TEXTURES {
            return;
        }
        live.sort_by_key(|(_, stamp)| *stamp);
        let drop_cnt = live.len() - MAX_EMOJI_TEXTURES;
        for (k, _) in live.into_iter().take(drop_cnt) {
            self.textures.remove(k);
        }
    }

    /// Replace monochrome emoji glyphs painted so far this frame with colour images.
    /// Call once, after all UI for the frame has been added.
    pub(super) fn paint(&mut self, ctx: &egui::Context) {
        let index = index();
        if index.images.is_empty() {
            return;
        }
        self.pass_counter = self.pass_counter.wrapping_add(1);
        self.drain_decoded(ctx);

        let mut layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
        if !layers.contains(&LayerId::background()) {
            layers.push(LayerId::background());
        }

        let pass = self.pass_counter;
        let patched_cache = &mut self.patched_cache;
        let hits = ctx.graphics_mut(|g| {
            let mut hits = Vec::new();
            for &layer in &layers {
                let Some(list) = g.get(layer) else { continue };
                for (shape, clipped) in list.all_entries().enumerate() {
                    let Shape::Text(text) = &clipped.shape else {
                        continue;
                    };
                    if text.angle != 0.0 {
                        continue;
                    }
                    let ptr = Arc::as_ptr(&text.galley) as usize;
                    if let Some(entry) = patched_cache.get_mut(&ptr) {
                        if entry.weak_orig.strong_count() > 0 {
                            entry.last_pass = pass;
                            if !entry.placements.is_empty() {
                                hits.push(TextHit {
                                    layer,
                                    shape,
                                    clip: clipped.clip_rect,
                                    placements: entry.placements.clone(),
                                    cached_patched: entry.patched.clone(),
                                });
                            }
                            continue;
                        }
                    }
                    let placements = galley_placements(index, &text.galley);
                    if placements.is_empty() {
                        continue;
                    }
                    patched_cache.insert(
                        ptr,
                        PatchedGalleyEntry {
                            weak_orig: Arc::downgrade(&text.galley),
                            patched: None,
                            placements: placements.clone(),
                            last_pass: pass,
                        },
                    );
                    hits.push(TextHit {
                        layer,
                        shape,
                        clip: clipped.clip_rect,
                        placements,
                        cached_patched: None,
                    });
                }
            }
            hits
        });
        if patched_cache.len() > MAX_PATCHED_GALLEY_CACHE {
            patched_cache.retain(|_, e| {
                e.weak_orig.strong_count() > 0 && pass.saturating_sub(e.last_pass) < 60
            });
        }
        if hits.is_empty() {
            return;
        }

        // Textures decode on a dedicated background thread; never block UI with PNG decode.
        let mut ids: HashMap<&'static str, TextureId> = HashMap::new();
        for placement in hits.iter().flat_map(|h| &h.placements) {
            if let Some(id) = self.texture(ctx, placement.key) {
                ids.insert(placement.key, id);
            }
        }
        if ids.is_empty() {
            return;
        }

        let mut built_patched: Vec<(usize, Arc<Galley>)> = Vec::new();
        ctx.graphics_mut(|g| {
            for hit in hits {
                let Some(list) = g.get_mut(hit.layer) else {
                    continue;
                };
                let mut images = Vec::new();
                list.mutate_shape(egui::layers::ShapeIdx(hit.shape), |clipped| {
                    let Shape::Text(text) = &mut clipped.shape else {
                        return;
                    };
                    let ptr = Arc::as_ptr(&text.galley) as usize;
                    if let Some(patched) = paint_hit(
                        text,
                        &hit.placements,
                        hit.cached_patched.as_ref(),
                        &ids,
                        &mut images,
                    ) {
                        built_patched.push((ptr, patched));
                    }
                });
                list.extend(hit.clip, images);
            }
        });
        for (ptr, patched) in built_patched {
            if let Some(entry) = self.patched_cache.get_mut(&ptr) {
                entry.patched = Some(patched);
            }
        }
    }

    fn texture(&mut self, ctx: &egui::Context, key: &'static str) -> Option<TextureId> {
        if let Some((stamp, handle_opt)) = self.textures.get_mut(key) {
            *stamp = self.pass_counter;
            return handle_opt.as_ref().map(TextureHandle::id);
        }
        if self.in_flight.insert(key) {
            self.ensure_decoder(ctx);
            if let Some(ref tx) = self.decode_tx {
                let _ = tx.send(key);
            }
        }
        None
    }
}

fn paint_hit(
    text: &mut TextShape,
    placements: &[Placement],
    cached_patched: Option<&Arc<Galley>>,
    ids: &HashMap<&'static str, TextureId>,
    images: &mut Vec<Shape>,
) -> Option<Arc<Galley>> {
    let tint = Color32::WHITE.gamma_multiply(text.opacity_factor);
    if let Some(patched) = cached_patched {
        for placement in placements {
            if let (Some(&id), Some(rect)) = (
                ids.get(placement.key),
                image_rect(patched, text.pos, placement),
            ) {
                images.push(Shape::image(
                    id,
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    tint,
                ));
            }
        }
        text.galley = Arc::clone(patched);
        return None;
    }

    let mut galley: Galley = (*text.galley).clone();
    let mut all_loaded = true;
    for placement in placements {
        let (Some(&id), Some(rect)) = (
            ids.get(placement.key),
            image_rect(&galley, text.pos, placement),
        ) else {
            all_loaded = false;
            continue;
        };
        hide_glyphs(&mut galley, placement.row, placement.glyphs.clone());
        images.push(Shape::image(
            id,
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        ));
    }
    let arc = Arc::new(galley);
    text.galley = Arc::clone(&arc);
    all_loaded.then_some(arc)
}
