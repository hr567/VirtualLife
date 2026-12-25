use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::OnceLock,
};
use virtual_life_core::{
    battle::{BattleGame, BattlePhase, BattleRules},
    rng::ReplayRng,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalogs() -> &'static (Value, Value, Value, Value, Value) {
    static DATA: OnceLock<(Value, Value, Value, Value, Value)> = OnceLock::new();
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
        (
            manifest,
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
            read("tests/fixtures/original-battle-portraits-gdi.json"),
            read("tests/fixtures/original-battle.json"),
        )
    })
}

fn fixture() -> &'static Value {
    &catalogs().3
}
fn original() -> &'static Value {
    &catalogs().4
}
fn original_title_draws() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_slice(
            &virtual_life_integration::read(
                root().join("tests/fixtures/original-battle-title-draws.json"),
            )
            .unwrap(),
        )
        .unwrap()
    })
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &catalogs().0;
    let hash = s(&manifest["resources"][resource], "/sha256");
    if let Some(observation) = fixture()["images"]
        .get(resource)
        .or_else(|| fixture()["effectPalettes"].get(resource))
    {
        assert_eq!(
            observation["sourceSha256"], hash,
            "original observed bytes: {resource}"
        );
    }
    virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path"))).unwrap()
}

fn context_key(game: &BattleGame) -> String {
    format!(
        "{}:{}:{}:{}",
        game.background, game.input.sex, game.player_class, game.enemy
    )
}

fn observed_indices(context: &str, resource: &str) -> [u8; 256] {
    let image = &fixture()["images"][resource];
    assert!(
        image.is_object(),
        "missing independent portrait observation {resource}"
    );
    let source_palette = image["sourcePalette"].as_u64().unwrap().to_string();
    let observation = fixture()["contexts"][context]["observations"][source_palette]
        .as_u64()
        .unwrap() as usize;
    let mapping = fixture()["observations"][observation]["indexMap"]
        .as_u64()
        .unwrap() as usize;
    let entries = a(&fixture()["indexMaps"][mapping], "");
    assert_eq!(entries.len(), 256);
    std::array::from_fn(|index| entries[index].as_u64().unwrap() as u8)
}

fn display_palette(context: &str, effect: &str) -> Vec<u8> {
    let palette = fixture()["contexts"][context]["palette"].as_u64().unwrap() as usize;
    let mut rgba: Vec<u8> = a(&fixture()["palettes"][palette], "/rgba")
        .iter()
        .map(|v| v.as_u64().unwrap() as u8)
        .collect();
    assert_eq!(rgba.len(), 1024);
    if !effect.is_empty() {
        let observed = &fixture()["effectPalettes"][effect];
        assert_eq!(observed["first"], 62, "effect palette {effect}");
        assert_eq!(observed["last"], 101);
        let colors = a(observed, "/rgba");
        assert_eq!(colors.len(), 40 * 4);
        for (index, color) in colors.iter().enumerate() {
            rgba[62 * 4 + index] = color.as_u64().unwrap() as u8;
        }
    }
    rgba
}

/// Independent 8-bit BMP row decoding; product decoders/index-map helpers are
/// deliberately excluded from the expected portrait pixels.
fn bitmap(resource: &str) -> (usize, usize, Vec<u8>) {
    let bytes = source(resource);
    let u32_at = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!(&bytes[..2], b"BM");
    assert_eq!(&bytes[28..30], &8_u16.to_le_bytes());
    assert_eq!(u32_at(30), 0);
    let (width, height) = (u32_at(18) as usize, u32_at(22) as usize);
    assert_eq!(fixture()["images"][resource]["width"], width);
    assert_eq!(fixture()["images"][resource]["height"], height);
    let start = u32_at(10) as usize;
    let pitch = (width + 3) & !3;
    let indices = (0..height)
        .flat_map(|row| {
            bytes[start + (height - row - 1) * pitch..start + (height - row - 1) * pitch + width]
                .to_vec()
        })
        .collect();
    (width, height, indices)
}

fn original_blit(canvas: &mut [u8], context: &str, effect: &str, resource: &str, x: i32, y: i32) {
    let (width, height, indices) = bitmap(resource);
    let mapping = observed_indices(context, resource);
    let palette = display_palette(context, effect);
    for row in 0..height {
        for column in 0..width {
            let destination = mapping[indices[row * width + column] as usize] as usize;
            let (dx, dy) = (x + column as i32, y + row as i32);
            if destination == 1 || !(0..640).contains(&dx) || !(0..480).contains(&dy) {
                continue;
            }
            let offset = (dy as usize * 640 + dx as usize) * 4;
            canvas[offset..offset + 4]
                .copy_from_slice(&palette[destination * 4..destination * 4 + 4]);
        }
    }
}

fn coordinates(context: &str) -> [usize; 4] {
    context
        .split(':')
        .map(|part| part.parse().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

fn controlled_stage_career(class: usize) -> (i16, i16) {
    if class < 25 {
        (6, class as i16)
    } else if class < 30 {
        ((class - 25) as i16, -1)
    } else {
        (6, -1)
    }
}

fn selected_titles(context: [usize; 4], player: bool) -> &'static Value {
    let [_, sex, class, enemy] = context;
    if !player {
        &fixture()["selection"]["enemyPortraits"][enemy]
    } else if class < 25 {
        &fixture()["selection"]["careerPortraits"][sex][class]
    } else {
        &fixture()["selection"]["studentPortraits"][sex][(class - 25).min(4)]
    }
}

fn title_sprites(frame: &SceneFrame, player: bool) -> Vec<&crate::scene::SceneSprite> {
    let prefix = if player {
        "battle-player-portrait-"
    } else {
        "battle-enemy-portrait-"
    };
    frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id.starts_with(prefix))
        .collect()
}

fn mapped_indices(pairs: &[[u8; 2]]) -> [u8; 256] {
    let mut table = std::array::from_fn(|index| index as u8);
    let mut seen = BTreeSet::new();
    for &[source, destination] in pairs {
        assert!(
            seen.insert(source),
            "duplicate source index in one construction mapping"
        );
        table[source as usize] = destination;
    }
    table
}

fn assert_used_indices(context: &str, resource: &str, pairs: &[[u8; 2]]) {
    let actual = mapped_indices(pairs);
    let expected = observed_indices(context, resource);
    for count in a(&fixture()["images"][resource], "/sourceIndexCounts") {
        let index = n(count, "/0") as usize;
        assert_eq!(
            actual[index], expected[index],
            "controlled constructor {context}, {resource}, source index {index}: retained numeric GDI destination"
        );
        assert!(
            !(62..=101).contains(&expected[index]),
            "the original used destination must survive every later effect palette: {context}, {resource}, {index}"
        );
    }
    assert_eq!(
        actual[1], 1,
        "destination transparency key: {context}, {resource}"
    );
}

fn assert_construction_sources(frame: &SceneFrame, context: [usize; 4], effect: &str) {
    let [background, sex, class, enemy] = context;
    let selection = &fixture()["selection"];
    assert_eq!(
        frame.palette.as_deref(),
        Some(s(&selection["backgrounds"][background], ""))
    );
    let mut expected = vec![
        (s(selection, "/panelPalette").to_owned(), 142, 161),
        (s(selection, "/cardPalette").to_owned(), 202, 254),
        (s(&selection["enemyActors"][enemy], "").to_owned(), 102, 141),
        (s(&selection["actors"][sex][class], "").to_owned(), 162, 201),
    ];
    if !effect.is_empty() {
        expected.push((effect.to_owned(), 62, 101));
    }
    assert_eq!(
        frame.palette_sections, expected,
        "original palette installation order for controlled constructor {context:?}"
    );
    assert!(frame.palette_rgba.is_none() && frame.palette_overrides.is_empty());
}

fn assert_title_pixels(
    frame: &SceneFrame,
    context: &str,
    effect: &str,
    bank: &mut ImageBank,
    label: &str,
) {
    let actual = rendered(frame, bank);
    let mut underlay = frame.clone();
    underlay.sprites.retain(|sprite| {
        !sprite.id.starts_with("battle-player-portrait-")
            && !sprite.id.starts_with("battle-enemy-portrait-")
    });
    let mut expected = rendered(&underlay, bank);
    for player in [false, true] {
        for sprite in title_sprites(frame, player) {
            original_blit(
                &mut expected,
                context,
                effect,
                &sprite.resource_id,
                sprite.x,
                sprite.y,
            );
        }
    }
    assert_pixels(label, &actual, &expected);
}

fn compose_snapshot(snapshot: &Value) -> SceneFrame {
    let (manifest, maps, rules, _, _) = catalogs();
    let mut frame = SceneFrame::default();
    super::compose(
        &mut frame,
        &SceneContent {
            manifest,
            maps,
            rules,
        },
        snapshot,
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
}

fn compose_game(game: &BattleGame) -> SceneFrame {
    compose_snapshot(&json!({"player":{"name":"原版回放"},
        "pending":{"kind":"battle","game":"ordinary","state":game}}))
}

/// Explicitly controlled renderer inputs, never an imported or rewritten save.
/// Attack visibility is selected here to exercise every constructor/selector
/// combination; the x86 replay tests separately prove reachable attack timing.
fn controlled_portrait_scene(
    background: usize,
    sex: usize,
    class: usize,
    enemy: usize,
    stage: i16,
    career: i16,
    player: bool,
    effect: &str,
) -> SceneFrame {
    let rendering = &catalogs().2["battle"]["rendering"];
    compose_snapshot(
        &json!({"pending":{"kind":"battle","game":"ordinary","state":{
            "phase":"playing", "input":{"sex":sex,"stage":stage,"career":career},
            "background":background,"playerClass":class,"enemy":enemy,"paletteResource":effect,
            "playerAttacking":player,"strongAttack":player,"enemyAttacking":!player,
            "attackPhase":if player {1} else {4},"enemyEffect":1,
            "drawnTitles":if player {[15,0]} else {[0,15]},
            "playerPortraitTimers":[0,0,0,0],"enemyPortraitTimers":[0,0,0,0],
            "resultStarted":false,"cardCount":0,"cards":[],"layers":[],
            "tracks":{"player0":rendering["actors"][sex][class][0],"enemy0":rendering["enemyActors"][enemy][0]},
            "maxHp":100,"enemyMaxHp":100,"displayedHp":100,"displayedEnemyHp":100
        }}}),
    )
}

fn rendered(frame: &SceneFrame, bank: &mut ImageBank) -> Vec<u8> {
    let mut frame = frame.clone();
    // Approved font substitutions are outside the bitmap constructor boundary.
    frame.texts.clear();
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|part| &part.0))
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
    canvas.compose(&frame, bank);
    assert!(
        bank.failures.is_empty(),
        "original battle resource decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

fn assert_pixels(label: &str, actual: &[u8], expected: &[u8]) {
    let differences: Vec<_> = actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
        .filter(|(_, (actual, expected))| actual != expected)
        .map(|(at, _)| at)
        .collect();
    let first = differences.first().map(|&at| {
        (
            at % 640,
            at / 640,
            &actual[at * 4..at * 4 + 4],
            &expected[at * 4..at * 4 + 4],
        )
    });
    assert!(
        differences.is_empty(),
        "{label}: {} pixels differ from independent construction GDI; first {first:?}",
        differences.len()
    );
}

fn initial_game(sequence: usize) -> (BattleGame, ReplayRng) {
    let case = &original()["sequences"][sequence];
    let rules: BattleRules = serde_json::from_value(catalogs().2["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let mut game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let before_opening = rng.clone();
    // The x86 loop fixture starts after VS at clock zero. Run the actual
    // per-frame opening transitions with a stationary clock to reach that
    // boundary; no attack state, game phase, save, or RNG is overwritten.
    for _ in 0..26 {
        game.tick(0, &mut rng);
    }
    assert_eq!(game.phase, BattlePhase::Intro);
    assert_eq!(rng, before_opening);
    while game.help {
        game.start().unwrap();
    }
    game.start().unwrap();
    assert_eq!(game.phase, BattlePhase::Playing);
    assert_eq!(game.clock_ms, 0);
    (game, rng)
}

fn frame_evidence(record: &Value) -> Value {
    if record["after"].is_object() {
        return record["after"].clone();
    }
    Value::Object(
        a(original(), "/frameFields")
            .iter()
            .zip(a(record, "/after"))
            .map(|(name, value)| (name.as_str().unwrap().to_owned(), value.clone()))
            .collect(),
    )
}

fn assert_domain_frame(
    game: &BattleGame,
    rng: &ReplayRng,
    expected: &Value,
    tracks: &mut BTreeMap<String, Value>,
    label: &str,
) {
    // Serialize only the assertion copy without its large static render catalog.
    let mut inspected = game.clone();
    inspected.rules.rendering = Value::Null;
    let actual = serde_json::to_value(inspected).unwrap();
    for (name, value) in expected.as_object().unwrap() {
        if ["cards", "tracks", "layers", "rngState", "rngDraws"].contains(&name.as_str()) {
            continue;
        }
        let wanted = if actual[name].is_boolean() && value.is_number() {
            json!(value.as_i64().unwrap() != 0)
        } else {
            value.clone()
        };
        assert_eq!(actual[name], wanted, "{label}: {name}");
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
    for change in a(expected, "/tracks") {
        tracks.insert(
            s(&original()["trackNames"][n(change, "/0") as usize], "").to_owned(),
            change[1].clone(),
        );
    }
    for (name, wanted) in tracks.iter() {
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
    let wanted: Vec<_> = a(expected, "/layers")
        .iter()
        .map(|layer| {
            let name = s(&original()["trackNames"][n(layer, "/0") as usize], "");
            json!([game.tracks[name].resource, layer[1], layer[2], layer[3]])
        })
        .collect();
    let actual: Vec<_> = game
        .layers
        .iter()
        .map(|layer| json!([layer.resource, layer.frame, layer.x, layer.y]))
        .collect();
    assert_eq!(actual, wanted, "{label}: drawn layers");
}

fn replay_frame(
    game: &mut BattleGame,
    rng: &mut ReplayRng,
    sequence: usize,
    index: usize,
    tracks: &mut BTreeMap<String, Value>,
) {
    let record = &original()["sequences"][sequence]["frames"][index];
    // These are the original fixture's per-loop input edges, consumed after
    // animation/dealing in tick. They are not forced attack-state outcomes.
    game.pending_select = record["select"].as_u64().map(|value| value as usize);
    game.pending_attack = b(record, "/attack");
    let time = n(record, "/time") as u32;
    game.tick(time - game.clock_ms, rng);
    assert_domain_frame(
        game,
        rng,
        &frame_evidence(record),
        tracks,
        &format!("sequence {sequence}, frame {index}, time {time}"),
    );
}

#[test]
fn original_battle_frame_43_preserves_constructed_portrait_indices_under_strong_effect_palette() {
    let (mut game, mut rng) = initial_game(0);
    let mut tracks = BTreeMap::new();
    for index in 0..=43 {
        replay_frame(&mut game, &mut rng, 0, index, &mut tracks);
    }
    assert_eq!(
        (game.clock_ms, game.player_actor, game.attack_phase),
        (4400, 2, 1)
    );
    assert!(
        game.player_attacking
            && game.strong_attack
            && !game.enemy_attacking
            && !game.result_started
    );
    let context = context_key(&game);
    assert_eq!(context, "4:0:27:0");
    assert_eq!(game.palette_resource, "cd/data/n222/cheffict/m28c2e.flc");
    let frame = compose_game(&game);
    let portrait = frame
        .sprites
        .iter()
        .find(|sprite| sprite.id == "battle-player-portrait-0")
        .unwrap();
    assert_eq!(
        (
            portrait.resource_id.as_str(),
            portrait.x,
            portrait.y,
            portrait.z
        ),
        ("install/pm0e/cf1.bmp", 300, 100, 70)
    );
    assert_eq!(portrait.transparent, Transparency::Index(1));
    let resource = portrait.resource_id.clone();
    let (width, height, indices) = bitmap(&resource);
    assert_eq!((width, height), (48, 48));
    assert_eq!(indices.iter().filter(|&&value| value == 70).count(), 384);
    assert_eq!(indices.iter().position(|&value| value == 70), Some(7));
    assert_eq!(observed_indices(&context, &resource)[70], 189);
    let palette = display_palette(&context, &game.palette_resource);
    assert_eq!(&palette[70 * 4..70 * 4 + 4], &[116, 116, 156, 255]);
    assert_eq!(&palette[189 * 4..189 * 4 + 4], &[8, 8, 8, 255]);
    let mut bank = ImageBank::default();
    let actual = rendered(&frame, &mut bank);
    let mut underlay = frame.clone();
    underlay
        .sprites
        .retain(|sprite| sprite.id != "battle-player-portrait-0");
    let mut expected = rendered(&underlay, &mut bank);
    original_blit(
        &mut expected,
        &context,
        &game.palette_resource,
        &resource,
        300,
        100,
    );
    let first = (100 * 640 + 307) * 4;
    assert_eq!(&expected[first..first + 4], &[8, 8, 8, 255]);
    assert_pixels(
        "actual original sequence 0 / frame 43 / complete cf1 portrait",
        &actual,
        &expected,
    );
}

#[test]
fn controlled_accepted_low_stage_careers_select_stage_portraits_without_changing_actor_class() {
    let case = &original()["sequences"][0];
    let rules: BattleRules = serde_json::from_value(catalogs().2["battle"].clone()).unwrap();
    for sex in 0..2 {
        for stage in 0..=7 {
            for career in [0, 24] {
                let mut input: virtual_life_core::battle::BattleInput =
                    serde_json::from_value(case["input"].clone()).unwrap();
                input.sex = sex;
                input.stage = stage;
                input.career = career;
                input.career_level = 1;
                let mut rng = ReplayRng::new(42);
                // These deliberately controlled low-stage/career combinations
                // are accepted domain inputs, not asserted natural life routes.
                let game = BattleGame::new(
                    input,
                    serde_json::from_value(case["persistent"].clone()).unwrap(),
                    &rules,
                    &mut rng,
                )
                .unwrap();
                assert_eq!(
                    game.player_class, career,
                    "the original actor class remains career-first"
                );
                let frame = controlled_portrait_scene(
                    game.background,
                    sex,
                    game.player_class as usize,
                    game.enemy,
                    stage,
                    career,
                    true,
                    "",
                );
                assert_eq!(
                    frame.palette_sections[3].0,
                    s(
                        &catalogs().2["battle"]["rendering"]["actors"][sex][career as usize][0],
                        "/resource"
                    ),
                    "portrait selection must not change the actor palette"
                );
                let expected = if stage <= 4 {
                    &fixture()["selection"]["studentPortraits"][sex][stage as usize]
                } else {
                    &fixture()["selection"]["careerPortraits"][sex][career as usize]
                };
                assert_eq!(a(expected, "").len(), 4, "independent PE portrait table");
                for expression in 0..4 {
                    let portrait = frame
                        .sprites
                        .iter()
                        .find(|sprite| sprite.id == format!("battle-player-portrait-{expression}"))
                        .unwrap();
                    assert_eq!(
                        portrait.resource_id,
                        s(&expected[expression], ""),
                        "controlled accepted input sex={sex}, stage={stage}, career={career}, expression={expression}: original portraits are stage-first"
                    );
                }
            }
        }
    }
}

#[test]
fn controlled_all_8370_constructors_keep_both_source_groups_and_all_selected_glyph_indices() {
    let coverage = &fixture()["coverage"];
    assert_eq!(coverage["complete"], true);
    assert_eq!(coverage["contexts"], 8370);
    assert_eq!(coverage["sourcePaletteGroups"], 2);
    assert_eq!(coverage["gdiStripObservations"], 15120);
    let mut resources = BTreeSet::new();
    let mut patterns: [BTreeSet<Vec<(u8, u8)>>; 2] = std::array::from_fn(|_| BTreeSet::new());
    let mut instances = 0;
    // This is a deliberately controlled constructor/renderer matrix. It does
    // not claim that every background, class, sex and enemy combination was
    // reached through natural play. The x86 input replays below cover timing.
    for (context, observation) in fixture()["contexts"].as_object().unwrap() {
        let [background, sex, class, enemy] = coordinates(context);
        assert_eq!(
            [
                n(observation, "/background") as usize,
                n(observation, "/sex") as usize,
                n(observation, "/playerClass") as usize,
                n(observation, "/enemy") as usize
            ],
            [background, sex, class, enemy]
        );
        // Probe both independently observed source groups even where all eight
        // titles selected in this context happen to use only one group.
        for (group, resource) in ["install/pm0e/a1.bmp", "install/pm0e/an3.bmp"]
            .into_iter()
            .enumerate()
        {
            assert_eq!(fixture()["images"][resource]["sourcePalette"], group);
            let actual = portrait_index_map(background, sex, class, enemy, resource);
            assert_used_indices(context, resource, &actual);
            let expected = observed_indices(context, resource);
            patterns[group].insert(
                a(&fixture()["images"][resource], "/sourceIndexCounts")
                    .iter()
                    .map(|count| {
                        let index = n(count, "/0") as u8;
                        (index, expected[index as usize])
                    })
                    .collect(),
            );
        }
        let (stage, career) = controlled_stage_career(class);
        for player in [false, true] {
            let frame =
                controlled_portrait_scene(background, sex, class, enemy, stage, career, player, "");
            assert_construction_sources(&frame, [background, sex, class, enemy], "");
            let sprites = title_sprites(&frame, player);
            assert_eq!(
                sprites.len(),
                4,
                "controlled four-glyph title {context}, player={player}"
            );
            assert!(title_sprites(&frame, !player).is_empty());
            let selected = selected_titles([background, sex, class, enemy], player);
            for (glyph, sprite) in sprites.into_iter().enumerate() {
                assert_eq!(
                    sprite.resource_id,
                    s(&selected[glyph], ""),
                    "independent PE title selection {context}, player={player}, glyph={glyph}"
                );
                assert_eq!(
                    (sprite.x, sprite.y, sprite.z),
                    (
                        (if player { 300 } else { 200 }) + glyph as i32 * 80,
                        100,
                        70
                    )
                );
                assert_eq!(sprite.transparent, Transparency::Index(1));
                assert!(sprite.palette.is_none() && sprite.rgb_index_map.is_empty());
                assert_used_indices(context, &sprite.resource_id, &sprite.index_map);
                resources.insert(sprite.resource_id.clone());
                instances += 1;
            }
        }
    }
    assert_eq!(instances, 8370 * 8);
    assert_eq!(resources.len(), 300);
    assert_eq!(
        patterns.map(|set| set.len()),
        [22, 2],
        "used numeric mappings include the background white alias and all dark-color destinations"
    );
    // Every independently decoded effect modifies precisely this disjoint
    // band. The numeric checks above prove stability for all 91 palettes,
    // without claiming 8370 x 91 separately rendered whole-screen captures.
    assert_eq!(fixture()["effectPalettes"].as_object().unwrap().len(), 91);
    for effect in fixture()["effectPalettes"].as_object().unwrap().values() {
        assert_eq!((n(effect, "/first"), n(effect, "/last")), (62, 101));
        assert_eq!(a(effect, "/rgba").len(), 40 * 4);
    }
}

#[test]
fn controlled_full_gdi_crosschecks_cover_all_300_title_resources_and_47_pixel_glyph() {
    let mut groups: BTreeMap<(String, bool), Vec<&Value>> = BTreeMap::new();
    for check in a(fixture(), "/fullImageCrossChecks") {
        let context = s(check, "/context");
        let resource = s(check, "/resource");
        let coordinates = coordinates(context);
        let player = a(selected_titles(coordinates, true), "")
            .iter()
            .any(|id| id == resource);
        let enemy = a(selected_titles(coordinates, false), "")
            .iter()
            .any(|id| id == resource);
        assert_ne!(
            player, enemy,
            "full native GDI image must identify one selected title: {context}, {resource}"
        );
        let expected = observed_indices(context, resource);
        for pair in a(check, "/indexMap") {
            assert_eq!(
                expected[n(pair, "/0") as usize],
                n(pair, "/1") as u8,
                "complete source BMP GDI agrees with independent strip: {context}, {resource}"
            );
        }
        groups
            .entry((context.to_owned(), player))
            .or_default()
            .push(check);
    }
    assert_eq!(groups.values().map(Vec::len).sum::<usize>(), 316);
    let mut bank = ImageBank::default();
    let mut resources = BTreeSet::new();
    let mut narrow = BTreeSet::new();
    for ((context, player), checks) in groups {
        let [background, sex, class, enemy] = coordinates(&context);
        let (stage, career) = controlled_stage_career(class);
        assert_eq!(checks.len(), 4);
        let effect = if player {
            s(&fixture()["selection"]["strongEffects"][sex][class], "")
        } else {
            s(&fixture()["selection"]["enemyEffects"][enemy][1], "")
        };
        for active_effect in ["", effect] {
            let frame = controlled_portrait_scene(
                background,
                sex,
                class,
                enemy,
                stage,
                career,
                player,
                active_effect,
            );
            assert_construction_sources(&frame, [background, sex, class, enemy], active_effect);
            for sprite in title_sprites(&frame, player) {
                let check = checks
                    .iter()
                    .find(|check| s(check, "/resource") == sprite.resource_id)
                    .unwrap();
                assert_eq!(
                    a(check, "/indexMap").len(),
                    a(
                        &fixture()["images"][&sprite.resource_id],
                        "/sourceIndexCounts"
                    )
                    .len()
                );
                let (width, height, indices) = bitmap(&sprite.resource_id);
                assert_eq!(
                    (sprite.width, sprite.height),
                    (Some(width as u32), Some(height as u32))
                );
                let mut counts = [0_usize; 256];
                for index in indices {
                    counts[index as usize] += 1;
                }
                let counts: Vec<_> = counts
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, count)| (count != 0).then_some(json!([index, count])))
                    .collect();
                assert_eq!(
                    json!(counts),
                    fixture()["images"][&sprite.resource_id]["sourceIndexCounts"]
                );
                if width != 48 {
                    narrow.insert((sprite.resource_id.clone(), width, height));
                }
                resources.insert(sprite.resource_id.clone());
            }
            assert_title_pixels(
                &frame,
                &context,
                active_effect,
                &mut bank,
                &format!(
                    "complete original title BMPs {context}, player={player}, effect={active_effect}"
                ),
            );
        }
    }
    assert_eq!(resources.len(), 300);
    assert_eq!(
        narrow,
        BTreeSet::from([("install/pm0e/an4.bmp".to_owned(), 47, 48)])
    );
    // Background 3 has equal white at indices 45 and 255. RGB equality alone
    // would miss this retained numeric alias, so check it before rendering.
    // Female career 13 contains both palette groups and the 47x48 glyph.
    let context = "3:1:13:0";
    let effect = s(&fixture()["selection"]["strongEffects"][1][13], "");
    let frame = controlled_portrait_scene(3, 1, 13, 0, 6, 13, true, effect);
    let mut groups = BTreeSet::new();
    for sprite in title_sprites(&frame, true) {
        assert_eq!(observed_indices(context, &sprite.resource_id)[255], 45);
        assert_eq!(mapped_indices(&sprite.index_map)[255], 45);
        groups.insert(n(
            &fixture()["images"][&sprite.resource_id],
            "/sourcePalette",
        ));
    }
    assert_eq!(groups, BTreeSet::from([0, 1]));
    assert_title_pixels(
        &frame,
        context,
        effect,
        &mut bank,
        "white alias and exact 47x48 glyph extent",
    );
}

fn assert_original_title_lifecycle(selected_sequence: usize) {
    let mut bank = ImageBank::default();
    let mut title_counts: [BTreeSet<usize>; 2] = std::array::from_fn(|_| BTreeSet::new());
    let mut complete_frames = BTreeMap::new();
    let mut sequences = BTreeSet::new();
    let mut differences = Vec::new();
    let mut restored_boundaries = 0;
    for case in a(original_title_draws(), "/cases")
        .iter()
        .filter(|case| n(case, "/sequence") as usize == selected_sequence)
    {
        let sequence = n(case, "/sequence") as usize;
        assert!(sequences.insert(sequence));
        for field in ["seed", "input", "persistent", "step", "mode"] {
            assert_eq!(
                case[field],
                original()["sequences"][sequence][field],
                "native draw trace must replay the unchanged original sequence {sequence}: {field}"
            );
        }
        let (mut game, mut rng) = initial_game(sequence);
        let context = context_key(&game);
        let coordinates = coordinates(&context);
        let mut effect = s(
            &fixture()["selection"]["strongEffects"][game.input.sex][game.player_class as usize],
            "",
        )
        .to_owned();
        let mut tracks = BTreeMap::new();
        let mut previous = None;
        for (index, draw_frame) in a(case, "/frames").iter().enumerate() {
            assert_eq!(n(draw_frame, "/index") as usize, index);
            assert_eq!(
                draw_frame["time"],
                original()["sequences"][sequence]["frames"][index]["time"]
            );
            replay_frame(&mut game, &mut rng, sequence, index, &mut tracks);
            assert_eq!(
                u64::from(rng.state),
                draw_frame["rngState"].as_u64().unwrap()
            );
            assert_eq!(rng.draws, draw_frame["rngDraws"].as_u64().unwrap());
            assert_eq!(a(draw_frame, "/drawnTitles").len(), 2);
            let observed: [u8; 2] = std::array::from_fn(|side| {
                u8::try_from(draw_frame["drawnTitles"][side].as_u64().unwrap()).unwrap()
            });
            if game.enemy_attacking && game.attack_phase == 4 && game.enemy_effect == 1 {
                effect = s(&fixture()["selection"]["enemyEffects"][game.enemy][1], "").to_owned();
            }
            assert_eq!(
                game.palette_resource, effect,
                "original sequence {sequence}, frame {index}: active and retained effect palette"
            );
            let frame = compose_game(&game);
            assert_construction_sources(&frame, coordinates, &effect);
            // These masks are actual virtual-blit calls from the isolated x86
            // helpers, not inferred from the final phase. A helper can draw
            // before its caller changes phase or returns from an attack.
            let differences_before = differences.len();
            for (side, player) in [true, false].into_iter().enumerate() {
                let sprites = title_sprites(&frame, player);
                let actual_mask = sprites.iter().fold(0_u8, |mask, sprite| {
                    let slot = sprite.id.rsplit('-').next().unwrap().parse::<u8>().unwrap();
                    assert!(slot < 4);
                    mask | (1 << slot)
                });
                if actual_mask != observed[side] {
                    differences.push((
                        sequence,
                        index,
                        player,
                        game.attack_phase,
                        actual_mask,
                        observed[side],
                    ));
                }
                assert_eq!(sprites.len(), actual_mask.count_ones() as usize);
                title_counts[side].insert(sprites.len());
                for sprite in sprites {
                    let glyph = sprite
                        .id
                        .rsplit('-')
                        .next()
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    assert_eq!(
                        sprite.resource_id,
                        s(&selected_titles(coordinates, player)[glyph], "")
                    );
                    assert_eq!(
                        (sprite.x, sprite.y, sprite.z),
                        (
                            (if player { 300 } else { 200 }) + glyph as i32 * 80,
                            100,
                            70
                        )
                    );
                    assert_used_indices(&context, &sprite.resource_id, &sprite.index_map);
                }
            }
            if differences.len() != differences_before {
                continue;
            }
            if (observed[0] != 0 && game.attack_phase != 1)
                || (observed[1] != 0 && game.attack_phase != 4)
            {
                let saved = serde_json::to_value(&game).unwrap();
                assert_eq!(
                    saved["drawnTitles"], draw_frame["drawnTitles"],
                    "save retains the actual title draw mask across a phase transition"
                );
                let restored: BattleGame = serde_json::from_value(saved).unwrap();
                let restored_frame = compose_game(&restored);
                for player in [true, false] {
                    assert_eq!(
                        title_sprites(&restored_frame, player),
                        title_sprites(&frame, player),
                        "same transition-frame title draw after serialized restoration"
                    );
                }
                restored_boundaries += 1;
            }
            let signature = (
                observed,
                game.attack_phase,
                effect.clone(),
                game.result_started,
            );
            if previous.as_ref() == Some(&signature) {
                continue;
            }
            previous = Some(signature);
            if observed != [0, 0] {
                assert_title_pixels(
                    &frame,
                    &context,
                    &effect,
                    &mut bank,
                    &format!(
                        "original x86 input sequence {sequence}, frame {index}, complete visible title glyphs"
                    ),
                );
                *complete_frames.entry(sequence).or_insert(0) += 1;
            }
        }
    }
    assert!(
        differences.is_empty(),
        "native title draws differ at (sequence, frame, player, post-phase, actual-mask, original-mask): {differences:?}"
    );
    assert_eq!(sequences, BTreeSet::from([selected_sequence]));
    let side = usize::from(selected_sequence == 3);
    assert!(
        [0, 2, 3, 4]
            .iter()
            .all(|count| title_counts[side].contains(count))
    );
    assert_eq!(title_counts[1 - side], BTreeSet::from([0]));
    assert!(
        restored_boundaries > 0,
        "an original drawn title must survive its phase-transition save"
    );
    assert!(
        complete_frames.values().all(|&count| count >= 4),
        "render complete reveal edges and the final frame drawn before the phase transition"
    );
}

#[test]
fn original_player_strong_title_lifecycle_keeps_constructed_colors_and_transition_save() {
    assert_original_title_lifecycle(0);
}

#[test]
fn original_enemy_strong_title_lifecycle_keeps_constructed_colors_and_transition_save() {
    assert_original_title_lifecycle(3);
}

#[test]
fn title_draw_masks_preserve_old_serialized_games_until_the_next_actual_tick() {
    let case = &original()["sequences"][0];
    let rules: BattleRules = serde_json::from_value(catalogs().2["battle"].clone()).unwrap();
    let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
    let game = BattleGame::new(
        serde_json::from_value(case["input"].clone()).unwrap(),
        serde_json::from_value(case["persistent"].clone()).unwrap(),
        &rules,
        &mut rng,
    )
    .unwrap();
    let mut legacy = serde_json::to_value(&game).unwrap();
    assert_eq!(legacy["drawnTitles"], json!([0, 0]));
    legacy.as_object_mut().unwrap().remove("drawnTitles");
    let mut restored: BattleGame = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&restored).unwrap(),
        legacy,
        "loading a pre-draw-mask battle must not add a key to its unchanged serialized payload"
    );
    restored.tick(100, &mut rng);
    assert_eq!(
        serde_json::to_value(&restored).unwrap()["drawnTitles"],
        json!([0, 0]),
        "the next real tick records exact draw state even when neither side draws a title"
    );
}
