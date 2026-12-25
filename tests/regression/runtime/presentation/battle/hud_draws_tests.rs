//! Native HUD calls are observed at three different points in one combat loop.
//! Replay real inputs through BattleGame, then compare the actual compositor.
use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Fixtures {
    manifest: Value,
    maps: Value,
    rules: Value,
    original: Value,
    native: Value,
    gdi: Value,
}

fn fixtures() -> &'static Fixtures {
    static DATA: OnceLock<Fixtures> = OnceLock::new();
    DATA.get_or_init(|| {
        let read = |path: &str| {
            serde_json::from_slice::<Value>(
                &virtual_life_integration::read(root().join(path)).unwrap(),
            )
            .unwrap()
        };
        let mut manifest = read("assets/manifest.json");
        manifest["_objects"] = Value::Object(
            a(&manifest, "/objects")
                .iter()
                .map(|object| (s(object, "/sha256").to_owned(), object.clone()))
                .collect(),
        );
        Fixtures {
            manifest,
            maps: read("assets/catalog/maps.json"),
            rules: read("assets/catalog/rules.json"),
            original: read("tests/fixtures/original-battle.json"),
            native: read("tests/fixtures/original-battle-hud-draws.json"),
            gdi: read("tests/fixtures/original-battle-retained-gdi.json"),
        }
    })
}

fn initial_game(sequence: usize) -> (BattleGame, ReplayRng) {
    let case = &fixtures().original["sequences"][sequence];
    let rules: BattleRules = serde_json::from_value(fixtures().rules["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let before_opening = rng.clone();
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert_eq!(
        rng, before_opening,
        "normal opening must not consume combat RNG"
    );
    while game.help {
        game.start().unwrap();
    }
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    assert_eq!(game.clock_ms, 0);
    (game, rng)
}

fn original_after(frame: &Value) -> Value {
    if frame["after"].is_object() {
        return frame["after"].clone();
    }
    Value::Object(
        a(&fixtures().original, "/frameFields")
            .iter()
            .zip(a(frame, "/after"))
            .map(|(name, value)| (name.as_str().unwrap().to_owned(), value.clone()))
            .collect(),
    )
}

fn scalar_state(game: &BattleGame, rng: &ReplayRng) -> Value {
    json!({"hp":game.hp,"enemyHp":game.enemy_hp,"displayedHp":game.displayed_hp,
        "displayedEnemyHp":game.displayed_enemy_hp,"playerTenths":game.player_tenths,
        "enemyTenths":game.enemy_tenths,"playerSeconds":game.player_seconds,"enemySeconds":game.enemy_seconds,
        "playerCooldown":game.player_cooldown,"enemyCooldown":game.enemy_cooldown,"remaining":game.remaining,
        "playerDamage":game.player_damage,"enemyDamage":game.enemy_damage,"attackPhase":game.attack_phase,
        "playerAttacking":game.player_attacking,"enemyAttacking":game.enemy_attacking,"dealing":game.dealing,
        "won":game.won,"lost":game.lost,"resultStarted":game.result_started,
        "rngState":rng.state,"rngDraws":rng.draws})
}

fn assert_scalars(actual: &Value, expected: &Value, label: &str) {
    for (field, value) in actual.as_object().unwrap() {
        let Some(wanted) = expected.get(field) else {
            continue;
        };
        let wanted = if value.is_boolean() && wanted.is_number() {
            json!(wanted.as_i64().unwrap() != 0)
        } else {
            wanted.clone()
        };
        assert_eq!(*value, wanted, "{label}: {field}");
    }
}

fn replay_frame(game: &mut BattleGame, rng: &mut ReplayRng, sequence: usize, index: usize) {
    let record = &fixtures().original["sequences"][sequence]["frames"][index];
    // These are the captured input edges consumed inside the native loop.
    // No HP, timer, phase, card, RNG, or retained drawing state is injected.
    game.pending_select = record["select"].as_u64().map(|value| value as usize);
    game.pending_attack = b(record, "/attack");
    let time = n(record, "/time") as u32;
    game.tick(time - game.clock_ms, rng);
    assert_scalars(
        &scalar_state(game, rng),
        &original_after(record),
        &format!("replay sequence {sequence}, frame {index}, time {time}"),
    );
}

fn assert_native_after(game: &BattleGame, rng: &ReplayRng, observed: &Value, label: &str) {
    let expected = &observed["after"];
    let mut inspected = game.clone();
    inspected.rules.rendering = Value::Null;
    let actual = serde_json::to_value(inspected).unwrap();
    for (field, value) in expected.as_object().unwrap() {
        if ["cards", "tracks", "layers", "rngState", "rngDraws"].contains(&field.as_str()) {
            continue;
        }
        let wanted = if actual[field].is_boolean() && value.is_number() {
            json!(value.as_i64().unwrap() != 0)
        } else {
            value.clone()
        };
        assert_eq!(actual[field], wanted, "{label}: {field}");
    }
    assert_eq!(
        json!(game.cards[..game.card_count]),
        expected["cards"],
        "{label}: cards"
    );
    assert_eq!(
        u64::from(rng.state),
        expected["rngState"].as_u64().unwrap(),
        "{label}: RNG state"
    );
    assert_eq!(
        rng.draws,
        expected["rngDraws"].as_u64().unwrap(),
        "{label}: RNG draws"
    );
    for (name, wanted) in expected["tracks"].as_object().unwrap() {
        let track = &game.tracks[name];
        assert_eq!(
            json!([
                track.frame,
                track.last_tick,
                i32::from(track.initial_frame),
                track.x,
                track.y
            ]),
            *wanted,
            "{label}: track {name}"
        );
    }
    let wanted = a(expected, "/layers")
        .iter()
        .map(|layer| {
            let name = s(&layer[0], "");
            json!([game.tracks[name].resource, layer[1], layer[2], layer[3]])
        })
        .collect::<Vec<_>>();
    let actual = game
        .layers
        .iter()
        .map(|layer| json!([layer.resource, layer.frame, layer.x, layer.y]))
        .collect::<Vec<_>>();
    assert_eq!(actual, wanted, "{label}: animation calls");
}

type Replayed = BTreeMap<(usize, usize), (BattleGame, ReplayRng)>;

fn replays() -> &'static Replayed {
    static DATA: OnceLock<Replayed> = OnceLock::new();
    DATA.get_or_init(|| {
        let data = fixtures();
        assert_eq!(data.native["sourceSha256"], data.original["sourceSha256"]);
        assert_eq!(data.native["sourceSha256"], data.gdi["sourceSha256"]);
        assert_eq!(
            data.native["verification"]["reverseFillRectsNormalized"],
            false
        );
        assert_eq!(
            data.native["verification"]["reverseFillFallbackPixelCalls"],
            0
        );
        let mut replays = BTreeMap::new();
        for case in a(&data.native, "/cases") {
            let sequence = n(case, "/sequenceIndex") as usize;
            for key in ["seed", "input", "persistent", "step", "mode"] {
                assert_eq!(
                    case[key], data.original["sequences"][sequence][key],
                    "native sequence {sequence}: {key}"
                );
            }
            let frames = a(case, "/frames");
            assert!(!frames.is_empty());
            assert!(
                frames
                    .windows(2)
                    .all(|pair| n(&pair[0], "/index") < n(&pair[1], "/index")),
                "native observations must have distinct ordered frame indices"
            );
            let (mut game, mut rng) = initial_game(sequence);
            let mut selected = frames.iter().peekable();
            for index in 0..=n(frames.last().unwrap(), "/index") as usize {
                replay_frame(&mut game, &mut rng, sequence, index);
                let Some(observed) = selected.peek() else {
                    break;
                };
                if n(observed, "/index") as usize != index {
                    continue;
                }
                let recorded = &data.original["sequences"][sequence]["frames"][index];
                for key in ["time", "select", "attack"] {
                    assert_eq!(
                        observed[key], recorded[key],
                        "native sequence {sequence}, frame {index}: {key}"
                    );
                }
                assert_native_after(
                    &game,
                    &rng,
                    observed,
                    &format!("independent native sequence {sequence}, frame {index}"),
                );
                assert!(
                    replays
                        .insert((sequence, index), (game.clone(), rng.clone()))
                        .is_none()
                );
                selected.next();
            }
            assert!(selected.next().is_none());
        }
        replays
    })
}

fn compose_game(game: &BattleGame, button_frame: u32) -> SceneFrame {
    let data = fixtures();
    let mut frame = SceneFrame::default();
    let ui = PresentationState {
        screen: Screen::Game,
        hover: (button_frame == 1).then(|| "battle-attack".into()),
        pressed: (button_frame == 2).then(|| "battle-attack".into()),
        ..Default::default()
    };
    super::compose(
        &mut frame,
        &SceneContent {
            manifest: &data.manifest,
            maps: &data.maps,
            rules: &data.rules,
        },
        &json!({"player":{"name":"原版HUD绘制回放"},"pending":{"kind":"battle","game":"ordinary","state":game}}),
        &ui,
    );
    frame
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &fixtures().manifest;
    let sha = s(&manifest["resources"][resource], "/sha256");
    virtual_life_integration::read(root().join(s(&manifest["_objects"][sha], "/path"))).unwrap()
}

fn category_id(id: &str, category: &str) -> bool {
    match category {
        "hp" => id.starts_with("hp-"),
        "cooldown" => id == "player-cooldown" || id == "enemy-cooldown",
        "button" => id == "battle-attack",
        "countdown" => id.starts_with("battle-time-"),
        _ => panic!("unknown native HUD category {category}"),
    }
}

fn render(frame: &SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|section| &section.0))
        .chain(frame.sprites.iter().map(|sprite| &sprite.resource_id))
        .chain(
            frame
                .sprites
                .iter()
                .filter_map(|sprite| sprite.palette.as_ref()),
        )
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(frame, bank);
    assert!(
        bank.failures.is_empty(),
        "native HUD media decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

fn context(game: &BattleGame) -> String {
    format!(
        "{}:{}:{}:{}",
        game.background, game.input.sex, game.player_class, game.enemy
    )
}

fn observed_palette(game: &BattleGame) -> Vec<u8> {
    let data = &fixtures().gdi;
    let palette = n(&data["contexts"][context(game)], "/palette") as usize;
    let mut colors = a(&data["palettes"][palette], "/rgba")
        .iter()
        .map(|value| value.as_u64().unwrap() as u8)
        .collect::<Vec<_>>();
    assert_eq!(colors.len(), 1024);
    if !game.palette_resource.is_empty() {
        let effect = &data["effectPalettes"][&game.palette_resource];
        assert_eq!((n(effect, "/first"), n(effect, "/last")), (62, 101));
        assert_eq!(a(effect, "/rgba").len(), 160);
        for (index, color) in a(effect, "/rgba").iter().enumerate() {
            colors[62 * 4 + index] = color.as_u64().unwrap() as u8;
        }
    }
    colors
}

fn observed_map(game: &BattleGame, resource: &str) -> [u8; 256] {
    let data = &fixtures().gdi;
    let group = n(&data["images"][resource], "/sourcePalette").to_string();
    let observation = data["contexts"][context(game)]["observations"][group]
        .as_u64()
        .unwrap() as usize;
    let map = n(&data["observations"][observation], "/indexMap") as usize;
    assert_eq!(a(&data["indexMaps"][map], "").len(), 256);
    std::array::from_fn(|index| data["indexMaps"][map][index].as_u64().unwrap() as u8)
}

fn pixel_difference(actual: &[u8], expected: &[u8]) -> (usize, Option<(usize, usize)>) {
    assert_eq!(actual.len(), 640 * 480 * 4);
    assert_eq!(actual.len(), expected.len());
    let mut count = 0;
    let mut first = None;
    for (index, (actual, expected)) in actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
    {
        if actual != expected {
            count += 1;
            first.get_or_insert((index % 640, index / 640));
        }
    }
    (count, first)
}

fn native_draws<'a>(observed: &'a Value, category: &str) -> Vec<&'a Value> {
    let draws = a(observed, "/draws")
        .iter()
        .filter(|draw| s(draw, "/category") == category)
        .collect::<Vec<_>>();
    assert!(
        draws
            .windows(2)
            .all(|pair| n(pair[0], "/order") < n(pair[1], "/order"))
    );
    draws
}

fn rect(value: &Value) -> [i32; 4] {
    std::array::from_fn(|i| value[i].as_i64().unwrap() as i32)
}

fn positive_rect(rect: [i32; 4]) -> Option<Rect> {
    let [left, top, right, bottom] = rect;
    (right > left && bottom > top)
        .then(|| Rect::new(left, top, (right - left) as u32, (bottom - top) as u32))
}

fn button_frame(observed: &Value) -> u32 {
    let draws = native_draws(observed, "button");
    assert!(
        draws.len() <= 1,
        "one original attack-button draw per iteration"
    );
    draws.first().map_or(0, |draw| n(draw, "/frame") as u32)
}

fn native_replacement(
    frame: &SceneFrame,
    game: &BattleGame,
    observed: &Value,
    category: &str,
) -> SceneFrame {
    // Keep the actual background, panels and all overlying animations. Only
    // replace this HUD component with the separately observed native calls.
    // This avoids manufacturing a difference where an invalid native black
    // fill is already hidden by the real black panel or by a later animation.
    let mut expected = frame.clone();
    expected
        .sprites
        .retain(|sprite| !category_id(&sprite.id, category));
    expected
        .fills
        .retain(|fill| !category_id(&fill.id, category));
    const STEP: i32 = 4096;
    for sprite in &mut expected.sprites {
        sprite.z *= STEP;
    }
    for fill in &mut expected.fills {
        fill.z *= STEP;
    }
    for text in &mut expected.texts {
        text.z *= STEP;
    }
    let base = match category {
        "hp" => 3,
        "cooldown" => 4,
        "button" => 80,
        "countdown" => 2,
        _ => unreachable!(),
    } * STEP;
    let palette = observed_palette(game);
    let draws = native_draws(observed, category);
    assert!(
        draws.len() < STEP as usize,
        "native call order must fit between surrounding scene layers"
    );
    for (order, draw) in draws.into_iter().enumerate() {
        let z = base + order as i32;
        let id = format!("native-{category}-{order}");
        match s(draw, "/kind") {
            "bitmap" => {
                let resource = s(draw, "/resource");
                let meta = &fixtures().gdi["images"][resource];
                assert!(
                    meta.is_object(),
                    "independently observed GDI mapping for {resource}"
                );
                assert_eq!(
                    meta["sourceSha256"],
                    fixtures().manifest["resources"][resource]["sha256"]
                );
                let mapping = observed_map(game, resource);
                let crop =
                    positive_rect(rect(&draw["crop"])).expect("original bitmap source rectangle");
                assert_eq!(
                    (crop.width, crop.height),
                    (n(draw, "/width") as u32, n(draw, "/height") as u32)
                );
                let transparent = if meta["transparent"].is_null() {
                    Transparency::Opaque
                } else if s(meta, "/transparent") == "firstPixel" {
                    Transparency::FirstPixel
                } else {
                    Transparency::Index(n(meta, "/transparent") as u8)
                };
                expected.sprites.push(crate::scene::SceneSprite {
                    id,
                    resource_id: resource.into(),
                    x: n(draw, "/x"),
                    y: n(draw, "/y"),
                    width: Some(crop.width),
                    height: Some(crop.height),
                    source: Some(crop),
                    transparent,
                    z,
                    index_map: mapping
                        .into_iter()
                        .enumerate()
                        .filter(|&(source, destination)| source != destination as usize)
                        .map(|(source, destination)| [source as u8, destination])
                        .collect(),
                    ..Default::default()
                });
            }
            "fill" => {
                // The original DD helper receives these LTRB coordinates.
                // Its reversed player rectangles fail and write no pixels;
                // do not normalize them into a different successful fill.
                let Some(bounds) = positive_rect(rect(&draw["deviceRect"])) else {
                    continue;
                };
                let index = n(draw, "/colorIndex") as usize;
                let color = palette[index * 4..index * 4 + 4].try_into().unwrap();
                expected.fills.push(crate::scene::SceneFill {
                    id,
                    bounds,
                    color,
                    z,
                    ..Default::default()
                });
            }
            kind => panic!("unexpected native HUD draw kind {kind}"),
        }
    }
    expected
}

fn normalized_geometry(
    frame: &SceneFrame,
    observed: &Value,
    category: &str,
) -> (Vec<Value>, Vec<Value>) {
    if category == "cooldown" {
        let actual = frame
            .fills
            .iter()
            .filter(|fill| category_id(&fill.id, category))
            .map(|fill| {
                let r = fill.bounds;
                json!([r.x, r.y, r.x + r.width as i32, r.y + r.height as i32])
            })
            .collect();
        let expected = native_draws(observed, category)
            .iter()
            .filter(|draw| s(draw, "/kind") == "fill")
            .filter_map(|draw| {
                positive_rect(rect(&draw["deviceRect"])).map(|_| draw["deviceRect"].clone())
            })
            .collect();
        return (actual, expected);
    }
    if category == "button" || category == "countdown" {
        let actual = frame
            .sprites
            .iter()
            .filter(|sprite| category_id(&sprite.id, category))
            .map(|sprite| {
                let meta = &fixtures().gdi["images"][&sprite.resource_id];
                let count = sprite.frame_count.unwrap_or(1).max(1);
                let mut source = sprite.source.unwrap_or(Rect::new(
                    0,
                    0,
                    n(meta, "/width") as u32,
                    n(meta, "/height") as u32 / count,
                ));
                if sprite.frame_count.is_some() {
                    source.y += (sprite.frame % count * (n(meta, "/height") as u32 / count)) as i32;
                }
                json!([
                    sprite.resource_id,
                    sprite.x,
                    sprite.y,
                    sprite.width.unwrap_or(source.width),
                    sprite.height.unwrap_or(source.height),
                    [
                        source.x,
                        source.y,
                        source.x + source.width as i32,
                        source.y + source.height as i32
                    ]
                ])
            })
            .collect();
        let expected = native_draws(observed, category)
            .iter()
            .map(|draw| {
                json!([
                    draw["resource"],
                    draw["x"],
                    draw["y"],
                    draw["width"],
                    draw["height"],
                    draw["crop"]
                ])
            })
            .collect();
        return (actual, expected);
    }
    (Vec::new(), Vec::new())
}

fn assert_native_hud(category: &str, required: &[(usize, usize)]) {
    let mut bank = ImageBank::default();
    let mut checked = Vec::new();
    let mut mismatches = Vec::new();
    for case in a(&fixtures().native, "/cases") {
        let sequence = n(case, "/sequenceIndex") as usize;
        for observed in a(case, "/frames") {
            let index = n(observed, "/index") as usize;
            let (game, _) = &replays()[&(sequence, index)];
            let frame = compose_game(game, button_frame(observed));
            let replacement = native_replacement(&frame, game, observed, category);
            let actual = render(&frame, &mut bank);
            let expected = render(&replacement, &mut bank);
            let (different_pixels, first) = pixel_difference(&actual, &expected);
            let (actual_geometry, native_geometry) =
                normalized_geometry(&frame, observed, category);
            if different_pixels != 0 || actual_geometry != native_geometry {
                mismatches.push(format!("sequence {sequence}, frame {index}, time {}: {different_pixels} visible pixels, first {first:?}; actual {actual_geometry:?}, native {native_geometry:?}",
                    observed["time"]));
            }
            checked.push((sequence, index));
        }
    }
    for anchor in required {
        assert!(
            checked.contains(anchor),
            "missing independent native {category} boundary {anchor:?}"
        );
    }
    assert!(
        mismatches.is_empty(),
        "{category}: {} of {} replayed frames differ from original calls; first mismatches:\n{}",
        mismatches.len(),
        checked.len(),
        mismatches
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn original_hp_draws_precede_smoothing_and_preserve_native_cached_bands() {
    assert_native_hud("hp", &[(0, 143), (1, 2017), (5, 235), (5, 236), (5, 239)]);
}

#[test]
fn original_cooldown_masks_use_the_value_before_attack_completion_resets_it() {
    assert_native_hud("cooldown", &[(0, 142), (2, 181)]);
}

#[test]
fn original_attack_button_keeps_its_accepted_click_and_timeout_draw() {
    assert_native_hud("button", &[(0, 18), (2, 559)]);
}

#[test]
fn original_countdown_digits_use_the_same_loop_clock_update() {
    assert_native_hud("countdown", &[(0, 8), (0, 9)]);
}

fn native_snapshot(sequence: usize, index: usize) -> &'static Value {
    let case = a(&fixtures().native, "/cases")
        .iter()
        .find(|case| n(case, "/sequenceIndex") as usize == sequence)
        .unwrap();
    a(case, "/frames")
        .iter()
        .find(|frame| n(frame, "/index") as usize == index)
        .unwrap()
}

fn assert_saved_hud_matches_native(
    game: &BattleGame,
    observed: &Value,
    bank: &mut ImageBank,
    label: &str,
) {
    // No current pointer press is supplied: a serialized release drawing must
    // retain its original pressed bitmap independently of ephemeral UI state.
    let frame = compose_game(game, 0);
    for category in ["hp", "cooldown", "button", "countdown"] {
        let expected = native_replacement(&frame, game, observed, category);
        assert_eq!(
            pixel_difference(&render(&frame, bank), &render(&expected, bank)),
            (0, None),
            "{label}: serialized {category} pixels"
        );
        let (actual, native) = normalized_geometry(&frame, observed, category);
        assert_eq!(actual, native, "{label}: serialized {category} geometry");
    }
}

fn assert_fixed_hud_absent(frame: &SceneFrame, label: &str) {
    for category in ["hp", "cooldown", "button", "countdown"] {
        assert!(
            !frame
                .sprites
                .iter()
                .any(|sprite| category_id(&sprite.id, category)),
            "{label}: stale {category} sprite"
        );
        assert!(
            !frame
                .fills
                .iter()
                .any(|fill| category_id(&fill.id, category)),
            "{label}: stale {category} fill"
        );
    }
}

fn legacy_hud_save(game: &BattleGame) -> (Value, BattleGame) {
    let mut saved = serde_json::to_value(game).unwrap();
    saved.as_object_mut().unwrap().remove("hpBars");
    saved.as_object_mut().unwrap().remove("drawnHud");
    let restored = serde_json::from_value(saved.clone()).unwrap();
    (saved, restored)
}

fn assert_inert_button(game: &BattleGame, frame_index: u32, label: &str) {
    let frame = compose_game(game, 0);
    let sprite = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "battle-attack")
        .unwrap();
    let control = frame
        .controls
        .iter()
        .find(|control| control.id == "battle-attack")
        .unwrap();
    assert_eq!(sprite.frame, frame_index, "{label}: retained bitmap frame");
    assert_eq!(
        control.action,
        Action::Noop,
        "{label}: a retained drawing must not accept a second attack"
    );
    assert!(
        !game.can_attack(),
        "{label}: domain attack guard remains current"
    );
}

#[test]
fn native_hud_cache_roundtrips_legacy_initialization_and_help_result_reward_boundaries() {
    let mut bank = ImageBank::default();

    // Opening and Intro have no combat HUD observation. Keeping the optional
    // fields absent also preserves captures written before combat starts.
    let case = &fixtures().original["sequences"][0];
    let rules: BattleRules = serde_json::from_value(fixtures().rules["battle"].clone()).unwrap();
    let mut entry_rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut entry = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut entry_rng,
    )
    .unwrap();
    for _ in 0..26 {
        let saved = serde_json::to_value(&entry).unwrap();
        assert!(saved.get("hpBars").is_none() && saved.get("drawnHud").is_none());
        assert_fixed_hud_absent(&compose_game(&entry, 0), "opening");
        entry.tick(0, &mut entry_rng);
    }
    assert_eq!(entry.phase, BattlePhase::Intro);
    entry.tick(0, &mut entry_rng);
    assert_fixed_hud_absent(&compose_game(&entry, 0), "intro");
    let saved_intro = serde_json::to_value(&entry).unwrap();
    assert!(saved_intro.get("hpBars").is_none() && saved_intro.get("drawnHud").is_none());
    let restored_intro: BattleGame = serde_json::from_value(saved_intro.clone()).unwrap();
    assert_eq!(serde_json::to_value(restored_intro).unwrap(), saved_intro);
    while entry.help {
        entry.start().unwrap();
    }
    entry.start().unwrap();
    assert!(entry.hp_bars.is_none() && entry.drawn_hud.is_none());
    replay_frame(&mut entry, &mut entry_rng, 0, 0);
    assert!(entry.hp_bars.is_some() && entry.drawn_hud.is_some());
    assert_saved_hud_matches_native(
        &entry,
        native_snapshot(0, 0),
        &mut bank,
        "first real combat tick",
    );

    // These are separate native values at one real accepted-release boundary:
    // the drawn HP is 900, smoothing cached 898, and attack setup reset the
    // public scalar to 869 without writing the native quotient/remainder.
    let (original, original_rng) = &replays()[&(5, 235)];
    let saved = serde_json::to_value(original).unwrap();
    assert_eq!(saved["drawnHud"]["hp"][0], 900);
    assert_eq!(saved["hpBars"][0], 898);
    assert_eq!(saved["displayedHp"], 869);
    let mut restored: BattleGame = serde_json::from_value(saved.clone()).unwrap();
    let mut restored_rng = original_rng.clone();
    assert_eq!(
        serde_json::to_value(&restored).unwrap(),
        saved,
        "new save preserves both drawing and next cache"
    );
    assert_inert_button(&restored, 2, "accepted release after new-save restore");
    assert_saved_hud_matches_native(
        &restored,
        native_snapshot(5, 235),
        &mut bank,
        "accepted-release save",
    );
    for index in 236..=239 {
        replay_frame(&mut restored, &mut restored_rng, 5, index);
        let snapshot = serde_json::to_value(&restored).unwrap();
        assert_eq!(snapshot["drawnHud"]["hp"][0], 898);
        assert_eq!(snapshot["hpBars"][0], 898);
        assert_eq!(snapshot["displayedHp"], 869);
        assert_saved_hud_matches_native(
            &restored,
            native_snapshot(5, index),
            &mut bank,
            &format!("restored native independent HP cache, frame {index}"),
        );
    }

    // An old save lacks the independent 898 cache. Loading or composing it
    // must not invent that lost history; the next tick initializes from its
    // available displayed HP 869. This is compatibility, not a native claim.
    let (legacy_saved, mut legacy) = legacy_hud_save(original);
    assert_eq!(serde_json::to_value(&legacy).unwrap(), legacy_saved);
    let fallback = compose_game(&legacy, 0);
    let full = fallback
        .sprites
        .iter()
        .find(|sprite| sprite.id == "hp-full-1")
        .unwrap();
    assert_eq!(
        (full.x, full.y, full.width),
        (563, 23, Some(59)),
        "legacy 869 HP fallback"
    );
    assert!(
        !fallback
            .sprites
            .iter()
            .any(|sprite| sprite.id == "battle-attack")
    );
    assert_eq!(
        serde_json::to_value(&legacy).unwrap(),
        legacy_saved,
        "compose must not backfill missing history"
    );
    assert!(legacy.hp_bars.is_none() && legacy.drawn_hud.is_none());
    let mut legacy_rng = original_rng.clone();
    replay_frame(&mut legacy, &mut legacy_rng, 5, 236);
    let initialized = serde_json::to_value(&legacy).unwrap();
    assert_eq!(initialized["hpBars"][0], 869);
    assert_eq!(initialized["drawnHud"]["hp"][0], 869);
    let initialized_frame = compose_game(&legacy, 0);
    let full = initialized_frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "hp-full-1")
        .unwrap();
    assert_eq!((full.x, full.width), (563, Some(59)));

    // At boundaries without lost independent cache history, old/new saves
    // converge on their next actual tick, including drawn pixels and RNG.
    for (sequence, index) in [(0, 18), (0, 142), (1, 2017)] {
        let (game, rng) = &replays()[&(sequence, index)];
        let saved = serde_json::to_value(game).unwrap();
        let mut modern: BattleGame = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(&modern).unwrap(), saved);
        assert_saved_hud_matches_native(
            &modern,
            native_snapshot(sequence, index),
            &mut bank,
            "normal new-save boundary",
        );
        let (old_saved, mut old) = legacy_hud_save(game);
        let old_frame = compose_game(&old, 0);
        assert_eq!(serde_json::to_value(&old).unwrap(), old_saved);
        assert!(old.hp_bars.is_none() && old.drawn_hud.is_none());
        if (sequence, index) == (0, 18) {
            assert!(
                !old_frame
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "battle-attack")
            );
            assert_inert_button(&modern, 2, "normal accepted-release save");
        } else if (sequence, index) == (0, 142) {
            let (draws, _) =
                normalized_geometry(&old_frame, native_snapshot(sequence, index), "cooldown");
            assert!(
                draws.contains(&json!([474, 45, 623, 56])),
                "old cooldown fallback uses its after-state zero"
            );
        } else {
            let full = old_frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "hp-full-1")
                .unwrap();
            assert_eq!(
                (full.x, full.width),
                (524, Some(98)),
                "old HP fallback uses its after-state 98"
            );
        }
        let (mut modern_rng, mut old_rng) = (rng.clone(), rng.clone());
        replay_frame(&mut modern, &mut modern_rng, sequence, index + 1);
        replay_frame(&mut old, &mut old_rng, sequence, index + 1);
        assert_eq!(
            old, modern,
            "old/new state converges after native sequence {sequence}, frame {index}"
        );
        assert_eq!(old_rng, modern_rng);
        assert_saved_hud_matches_native(
            &old,
            native_snapshot(sequence, index + 1),
            &mut bank,
            "first native tick after legacy save",
        );
    }

    // Help draws no fixed HUD. Its zero-time animation frame clears only the
    // last draw observation, preserving the independent HP cache for return.
    let mut help = original.clone();
    let mut help_rng = original_rng.clone();
    let cache = help.hp_bars;
    help.show_help().unwrap();
    assert_fixed_hud_absent(&compose_game(&help, 0), "help entered before next tick");
    help.tick(0, &mut help_rng);
    assert!(help.drawn_hud.is_none());
    assert_eq!(help.hp_bars, cache);
    assert_fixed_hud_absent(&compose_game(&help, 0), "help animation frame");
    let saved_help = serde_json::to_value(&help).unwrap();
    let mut help: BattleGame = serde_json::from_value(saved_help.clone()).unwrap();
    assert_eq!(serde_json::to_value(&help).unwrap(), saved_help);
    while help.help {
        help.start().unwrap();
    }
    assert!(help.drawn_hud.is_none());
    assert_eq!(help.hp_bars, cache);
    replay_frame(&mut help, &mut help_rng, 5, 236);
    assert_eq!(help.drawn_hud.as_ref().unwrap().hp[0], 898);
    assert_eq!(help.hp_bars, cache);
    assert_saved_hud_matches_native(
        &help,
        native_snapshot(5, 236),
        &mut bank,
        "first real tick after help",
    );

    // The timeout frame retains one inert button drawing; the following
    // result frame removes it. The last Result submission remains visible
    // until the first actual Reward iteration replaces it.
    let (result, result_rng) = &replays()[&(2, 559)];
    assert_eq!(result.phase, BattlePhase::Result);
    let saved_result = serde_json::to_value(result).unwrap();
    let mut result: BattleGame = serde_json::from_value(saved_result.clone()).unwrap();
    let mut result_rng = result_rng.clone();
    assert_eq!(serde_json::to_value(&result).unwrap(), saved_result);
    assert_inert_button(&result, 0, "timeout-tail save");
    assert_saved_hud_matches_native(
        &result,
        native_snapshot(2, 559),
        &mut bank,
        "timeout-tail save",
    );
    for index in 560..=561 {
        replay_frame(&mut result, &mut result_rng, 2, index);
        assert!(!result.drawn_hud.as_ref().unwrap().attack_button);
        assert!(
            !compose_game(&result, 0)
                .sprites
                .iter()
                .any(|sprite| sprite.id == "battle-attack")
        );
        assert_saved_hud_matches_native(
            &result,
            native_snapshot(2, index),
            &mut bank,
            "result frame after timeout tail",
        );
    }
    for _ in 0..40 {
        if result.phase != BattlePhase::Result {
            break;
        }
        result.tick(150, &mut result_rng);
    }
    assert_eq!(result.phase, BattlePhase::Reward);
    assert!(
        compose_game(&result, 0)
            .sprites
            .iter()
            .any(|sprite| category_id(&sprite.id, "hp")),
        "the Reward transition still presents the last Result HUD submission"
    );
    let cache = result.hp_bars;
    result.tick(0, &mut result_rng);
    assert_eq!(result.phase, BattlePhase::Reward);
    assert!(result.drawn_hud.is_none());
    assert_eq!(result.hp_bars, cache);
    assert_fixed_hud_absent(&compose_game(&result, 0), "reward animation");
    let saved_reward = serde_json::to_value(&result).unwrap();
    let reward: BattleGame = serde_json::from_value(saved_reward.clone()).unwrap();
    assert_eq!(serde_json::to_value(&reward).unwrap(), saved_reward);

    // The fresh phase oracle executes the complete original timeout sequence
    // and records both its final Result submission and first Bonus iteration.
    // Compare actual HUD pixels/geometry rather than inferring them from phase.
    let phases: Value = serde_json::from_slice(
        &virtual_life_integration::read(
            root().join("tests/fixtures/original-battle-phase-draws.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(phases["sourceSha256"], fixtures().original["sourceSha256"]);
    let case = a(&phases, "/resultCases")
        .iter()
        .find(|case| n(case, "/sequenceIndex") == 3)
        .unwrap();
    for key in ["seed", "input", "persistent", "step", "mode"] {
        assert_eq!(
            case[key],
            fixtures().original["sequences"][3][key],
            "final Result native input: {key}"
        );
    }
    let prefix = n(case, "/executedPrefixLength") as usize;
    assert_eq!(
        prefix,
        a(&fixtures().original["sequences"][3], "/frames").len()
    );
    let (mut result, mut result_rng) = initial_game(3);
    for index in 0..prefix {
        replay_frame(&mut result, &mut result_rng, 3, index);
    }
    let observed = a(case, "/frames").last().unwrap();
    assert_eq!(n(observed, "/index") as usize + 1, prefix);
    assert_native_after(
        &result,
        &result_rng,
        observed,
        "fresh native final timeout Result",
    );
    assert_eq!(result.phase, BattlePhase::Reward);
    assert!(!native_draws(observed, "hp").is_empty());
    assert_saved_hud_matches_native(
        &result,
        observed,
        &mut bank,
        "final Result submitted before Reward",
    );
    let saved = serde_json::to_value(&result).unwrap();
    let mut restored: BattleGame = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(serde_json::to_value(&restored).unwrap(), saved);
    assert_saved_hud_matches_native(
        &restored,
        observed,
        &mut bank,
        "restored final Result submission",
    );
    let first_reward = &case["firstReward"];
    assert_eq!(n(first_reward, "/time") as u32, restored.clock_ms);
    assert_eq!(first_reward["clockDeltaAfterFinalResult"], 0);
    let before_rng = result_rng.clone();
    restored.tick(0, &mut result_rng);
    assert_eq!(result_rng, before_rng);
    assert_eq!(restored.phase, BattlePhase::Reward);
    assert_fixed_hud_absent(&compose_game(&restored, 0), "first native Reward iteration");
    assert_saved_hud_matches_native(
        &restored,
        first_reward,
        &mut bank,
        "native first Reward has no HUD submissions",
    );
}
