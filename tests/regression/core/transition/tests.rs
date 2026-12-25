use serde_json::Value;
use virtual_life_core::rng::ReplayRng;
use virtual_life_core::transition::*;

fn hash_words(values: impl IntoIterator<Item = u32>) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for value in values {
        for byte in value.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    format!("{hash:016x}")
}
fn column_hash(value: &NativeTransition) -> String {
    hash_words(
        value
            .columns
            .iter()
            .flat_map(|c| [u32::from(c.speed), u32::from(c.y), u32::from(c.finished)]),
    )
}
fn blit_hash(value: &NativeTransition) -> String {
    hash_words(value.blits.iter().flat_map(|r| {
        [
            u32::from(r.x),
            u32::from(r.y),
            u32::from(r.width),
            u32::from(r.height),
        ]
    }))
}
fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in bytes.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}
fn pixels(seed: u32, source: bool) -> Vec<u8> {
    (0u32..480)
        .flat_map(|y| {
            (0u32..640).map(move |x| {
                if source {
                    x.wrapping_mul(7).wrapping_add(y * 13).wrapping_add(seed) as u8
                } else {
                    (x ^ y ^ seed ^ 0xa5) as u8
                }
            })
        })
        .collect()
}
fn copy_blits(value: &NativeTransition, front: &mut [u8], source: &[u8]) {
    for r in &value.blits {
        for y in r.y..r.y + r.height {
            let start = usize::from(y) * 640 + usize::from(r.x);
            let end = start + usize::from(r.width);
            front[start..end].copy_from_slice(&source[start..end]);
        }
    }
}
fn check_state(
    value: &NativeTransition,
    rng: &ReplayRng,
    frame: &Value,
    front: &[u8],
    draws: bool,
) {
    assert_eq!(u64::from(value.clock_ms), frame["time"].as_u64().unwrap());
    assert_eq!(u64::from(rng.state), frame["rngState"].as_u64().unwrap());
    assert_eq!(rng.draws, frame["rngDraws"].as_u64().unwrap());
    assert_eq!(
        u64::from(adler32(front)),
        frame["frontAdler32"].as_u64().unwrap()
    );
    if frame.get("columnsHash").is_some() {
        assert_eq!(column_hash(value), frame["columnsHash"].as_str().unwrap());
    }
    if draws {
        assert_eq!(blit_hash(value), frame["blitsHash"].as_str().unwrap());
        assert_eq!(
            value.blits.len() as u64,
            frame["blitCount"].as_u64().unwrap()
        );
    }
    assert!(value.valid_saved_state());
}

#[test]
fn transitions_match_complete_original_x86_functions_and_pixel_copies() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../fixtures/original-transitions.json")).unwrap();
    for case in vectors["cases"].as_array().unwrap() {
        let seed = case["seed"].as_u64().unwrap() as u32;
        let seconds = case["seconds"].as_u64().unwrap() as u32;
        let unit = case["unit"].as_u64().unwrap() as u16;
        let mut rng = ReplayRng::new(u64::from(seed));
        let rain = case["kind"] == "rain";
        let mut value = if rain {
            NativeTransition::rain(seconds, unit, &mut rng)
        } else {
            NativeTransition::mosaic(seconds, unit, &mut rng)
        };
        let mut front = pixels(seed, false);
        let source = pixels(seed, true);
        check_state(&value, &rng, &case["initial"], &front, true);
        assert_eq!(
            u64::from(value.unit_size),
            case["normalizedUnit"].as_u64().unwrap()
        );
        if rain && value.sleep_ms != 0 {
            for frame in case["frames"].as_array().unwrap() {
                assert_eq!(value.tick(value.sleep_ms, &mut rng), 0);
                copy_blits(&value, &mut front, &source);
                check_state(&value, &rng, frame, &front, true);
            }
        } else {
            if !rain {
                assert_eq!(serde_json::to_value(&value.order).unwrap(), case["order"]);
            }
            assert_eq!(value.tick(0, &mut rng), 0);
            copy_blits(&value, &mut front, &source);
            let last = case["frames"].as_array().unwrap().last().unwrap();
            check_state(&value, &rng, last, &front, !rain);
            assert_eq!(blit_hash(&value), case["allBlitsHash"].as_str().unwrap());
            assert_eq!(
                value.blits.len() as u64,
                case["allBlitCount"].as_u64().unwrap()
            );
        }
        assert!(value.finished, "{case}");
        assert_eq!(front, source);
        assert_eq!(
            value.steps as usize,
            case["frames"].as_array().unwrap().len()
        );
        assert_eq!(
            u64::from(rng.state),
            case["finalRngState"].as_u64().unwrap()
        );
        assert_eq!(rng.draws, case["finalRngDraws"].as_u64().unwrap());
    }
}

#[test]
fn transition_save_resume_preserves_partial_sleeps_and_oversized_updates() {
    let mut rng = ReplayRng::new(42);
    let mut value = NativeTransition::rain(1, 2, &mut rng);
    assert_eq!(rng.draws, 320);
    assert_eq!(value.tick(7, &mut rng), 0);
    assert_eq!(value.wait_remaining_ms, 13);
    assert!(value.blits.is_empty());
    let mut saved: NativeTransition =
        serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
    let mut saved_rng: ReplayRng =
        serde_json::from_str(&serde_json::to_string(&rng).unwrap()).unwrap();
    for delta in [0, 12, 1, 16, 4, 63, 1000] {
        assert_eq!(
            value.tick(delta, &mut rng),
            saved.tick(delta, &mut saved_rng)
        );
        assert_eq!(value, saved);
        assert_eq!(rng, saved_rng);
    }
    assert!(value.finished);
    assert_eq!(value.clock_ms, 760);
    assert_eq!(value.steps, 38);
    let old_rng = rng.clone();
    assert_eq!(value.tick(500, &mut rng), 500);
    assert_eq!(rng, old_rng);
    assert!(value.blits.is_empty());
    let mut large_rng = ReplayRng::new(42);
    let mut large = NativeTransition::rain(1, 2, &mut large_rng);
    assert_eq!(large.tick(10_000, &mut large_rng), 9240);
    large.blits.clear();
    assert_eq!(large, value);
    assert_eq!(large_rng, rng);
    let mut corrupt = large.clone();
    corrupt.columns[0].speed = 0;
    assert!(!corrupt.valid_saved_state());
    let mut tiles = NativeTransition::mosaic(2, 16, &mut rng);
    assert!(tiles.valid_saved_state());
    tiles.order[1] = tiles.order[0];
    assert!(!tiles.valid_saved_state());
}
