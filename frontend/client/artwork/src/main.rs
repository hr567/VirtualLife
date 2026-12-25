//! Rebuild the outline atlas using the original GBK typeface.
use serde_json::Value;
use std::{fs, path::Path};
fn read(p: &str) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn main() {
    let dir = std::env::args().nth(1).expect("output directory");
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).unwrap();
    let disc = read("framework/data/manifest.json");
    let objects = disc["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["sha256"].as_str().unwrap(), o))
        .collect();
    type_atlas(dir, &disc, &objects);
}
// Fit the original disc's outline font to fixed cells. Keep logical advances in the game.
fn type_atlas(dir: &Path, disc: &Value, objects: &std::collections::HashMap<&str, &Value>) {
    use swash::{
        FontRef,
        scale::{Render, ScaleContext, Source},
    };
    let obj = objects[disc["resources"]["cd/data/evaluate/evaluate.ttf"]["sha256"]
        .as_str()
        .unwrap()];
    let bytes = fs::read(Path::new("graphics-2d").join(obj["path"].as_str().unwrap())).unwrap();
    let font = FontRef::from_index(&bytes, 0).unwrap();
    let mut ctx = ScaleContext::new();
    let mut scaler = ctx.builder(font).size(37.).build();
    let mut atlas = vec![0u8; 4000 * 3040];
    let mut rendered = 0;
    for (index, c) in read("framework/data/catalog/glyphs.json")["characters"]
        .as_str()
        .unwrap()
        .chars()
        .enumerate()
    {
        if c.is_whitespace() {
            continue;
        }
        let id = legacy_glyph(&bytes, c).unwrap_or(0);
        if id == 0 {
            continue;
        }
        if let Some(img) = Render::new(&[Source::Outline]).render(&mut scaler, id) {
            rendered += 1;
            let w = img.placement.width as usize;
            let h = img.placement.height as usize;
            let x0 = index % 100 * 40 + 40usize.saturating_sub(w) / 2;
            let y0 = index / 100 * 40
                + if c.is_ascii() {
                    (32 - img.placement.top).clamp(0, 39) as usize
                } else {
                    40usize.saturating_sub(h) / 2
                };
            for y in 0..h.min(index / 100 * 40 + 40 - y0) {
                for x in 0..w.min(40) {
                    atlas[(y + y0) * 4000 + x + x0] = img.data[y * w + x];
                }
            }
        }
    }
    assert!(rendered > 7000, "only {rendered} glyphs rendered");
    fs::write(dir.join("glyphs.mask"), atlas).unwrap();
} // The disc's font only provides Microsoft PRC (GBK), cmap format 2.
// Each lead byte points at a subheader, which addresses glyph IDs by trail byte.
fn legacy_glyph(font: &[u8], ch: char) -> Option<u16> {
    let word = |i: usize| u16::from_be_bytes(font[i..i + 2].try_into().unwrap()) as usize;
    let long = |i: usize| word(i) * 65536 + word(i + 2);
    let table = (12..12 + word(4) * 16)
        .step_by(16)
        .find(|&i| &font[i..i + 4] == b"cmap")?;
    let cmap = long(table + 8);
    let sub = cmap + long(cmap + 8);
    assert_eq!(word(sub), 2);
    let mut utf8 = [0; 4];
    let (bytes, _, invalid) = encoding_rs::GBK.encode(ch.encode_utf8(&mut utf8));
    if invalid {
        return None;
    }
    let (lead, trail) = match bytes.as_ref() {
        [a, b] => (*a as usize, *b as usize),
        [b] => (0, *b as usize),
        _ => return None,
    };
    let at = sub + 6 + 512 + word(sub + 6 + lead * 2);
    let index = trail.checked_sub(word(at))?;
    if index >= word(at + 2) {
        return None;
    }
    let id = word(at + 6 + word(at + 6) + index * 2);
    (id != 0).then_some((id + word(at + 4)) as u16)
}
