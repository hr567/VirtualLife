use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{collections::BTreeSet, path::PathBuf, sync::OnceLock};
use virtual_life_core::{
    battle::{BattleGame, BattlePhase},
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
            read("tests/fixtures/original-battle-versus-gdi.json"),
            read("tests/fixtures/browser-battle.json"),
        )
    })
}

fn fixture() -> &'static Value {
    &catalogs().3
}

fn source(resource: &str) -> Vec<u8> {
    let manifest = &catalogs().0;
    let hash = s(&manifest["resources"][resource], "/sha256");
    assert_eq!(
        fixture()["images"][resource]["sourceSha256"],
        hash,
        "the independent GDI observation must describe the original BMP: {resource}"
    );
    virtual_life_integration::read(root().join(s(&manifest["_objects"][hash], "/path"))).unwrap()
}

fn blank() -> Vec<u8> {
    [0, 0, 0, 255].repeat(640 * 480)
}

/// Decode original uncompressed BMP rows without the product BMP decoder,
/// then apply independently observed GDI indices and the destination key.
fn original_blit(canvas: &mut [u8], resource: &str, x: i32, y: i32) {
    let bytes = source(resource);
    assert_eq!(&bytes[..2], b"BM");
    let u32_at = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!(&bytes[28..30], &8_u16.to_le_bytes());
    assert_eq!(u32_at(30), 0);
    let (width, height) = (u32_at(18) as usize, u32_at(22) as usize);
    assert_eq!(fixture()["images"][resource]["width"], width);
    assert_eq!(fixture()["images"][resource]["height"], height);
    let start = u32_at(10) as usize;
    let pitch = (width + 3) & !3;
    let mut mapping = [None; 256];
    for pair in a(&fixture()["images"][resource], "/indexMap") {
        mapping[n(pair, "/0") as usize] = Some(n(pair, "/1") as usize);
    }
    let palette = a(fixture(), "/palette/rgba");
    assert_eq!(palette.len(), 1024);
    for row in 0..height {
        for column in 0..width {
            let before = bytes[start + (height - row - 1) * pitch + column] as usize;
            let after =
                mapping[before].expect("every used original index was observed through GDI");
            let (dx, dy) = (x + column as i32, y + row as i32);
            if after == 1 || !(0..640).contains(&dx) || !(0..480).contains(&dy) {
                continue;
            }
            let at = (dy as usize * 640 + dx as usize) * 4;
            for channel in 0..4 {
                canvas[at + channel] = palette[after * 4 + channel].as_u64().unwrap() as u8;
            }
        }
    }
}

fn compose_game(game: &BattleGame) -> SceneFrame {
    let (manifest, maps, rules, _, saved) = catalogs();
    let mut snapshot = saved["state"].clone();
    snapshot["pending"]["state"] = serde_json::to_value(game).unwrap();
    let mut frame = SceneFrame::default();
    super::compose(
        &mut frame,
        &SceneContent {
            manifest,
            maps,
            rules,
        },
        &snapshot,
        &PresentationState {
            screen: Screen::Game,
            ..Default::default()
        },
    );
    frame
}

fn rendered(mut frame: SceneFrame) -> Vec<u8> {
    // Font choice is separately approved; compare every image pixel while
    // retaining the actual scene palette, index maps, transparency and order.
    frame.texts.clear();
    let mut bank = ImageBank::default();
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
    canvas.compose(&frame, &mut bank);
    assert!(
        bank.failures.is_empty(),
        "original VS asset decoding: {:?}",
        bank.failures
    );
    canvas.rgba
}

fn assert_pixels(label: &str, actual: &[u8], expected: &[u8]) {
    let differences: Vec<_> = actual
        .chunks_exact(4)
        .zip(expected.chunks_exact(4))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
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
        "{label}: {} pixels differ from original offscreen GDI; first {first:?}",
        differences.len()
    );
}

fn approach_closed_doors(game: &mut BattleGame, rng: &mut ReplayRng) {
    let before = rng.clone();
    assert_eq!(game.phase, BattlePhase::Opening);
    for _ in 0..25 {
        game.tick(16, rng);
    }
    assert_eq!(game.phase, BattlePhase::Opening);
    assert!(game.show_opening);
    assert_eq!((game.opening_left_x, game.opening_right_x), (-12, 240));
    assert_eq!(
        *rng, before,
        "VS movement does not consume gameplay randomness"
    );
}

#[test]
fn the_approaching_doors_carry_original_portraits_until_the_intro_is_ready() {
    let saved = &catalogs().4["state"];
    let mut game: BattleGame = serde_json::from_value(saved["pending"]["state"].clone()).unwrap();
    let mut rng: ReplayRng = serde_json::from_value(saved["rng"].clone()).unwrap();
    approach_closed_doors(&mut game, &mut rng);
    let frame = compose_game(&game);
    assert_eq!(
        frame.palette.as_deref(),
        Some(s(fixture(), "/palette/resource"))
    );
    assert!(frame.palette_sections.is_empty());
    assert_eq!(frame.sprites.len(), 4);
    let expected_layers = [
        ("versus-door-0", s(fixture(), "/selection/doors/0"), -12, 0),
        ("versus-door-1", s(fixture(), "/selection/doors/1"), 240, 0),
        (
            "versus-enemy",
            s(fixture(), "/fixtureCase/resources/0"),
            11,
            24,
        ),
        (
            "versus-player",
            s(fixture(), "/fixtureCase/resources/1"),
            535,
            347,
        ),
    ];
    let mut expected = blank();
    for (id, resource, x, y) in expected_layers {
        let sprite = frame.sprites.iter().find(|sprite| sprite.id == id).unwrap();
        assert_eq!(
            (sprite.resource_id.as_str(), sprite.x, sprite.y),
            (resource, x, y)
        );
        original_blit(&mut expected, resource, x, y);
    }
    assert_pixels("saved battle final VS frame", &rendered(frame), &expected);
    game.tick(16, &mut rng);
    assert_eq!(game.phase, BattlePhase::Intro);
    assert!(
        compose_game(&game)
            .sprites
            .iter()
            .all(|sprite| !sprite.id.starts_with("versus-"))
    );
    game.tick(16, &mut rng);
    assert!(!game.show_opening);
}

#[test]
fn all_original_versus_table_resources_match_complete_gdi_bitmaps() {
    let template: BattleGame =
        serde_json::from_value(catalogs().4["state"]["pending"]["state"].clone()).unwrap();
    let mut cases = Vec::new();
    for enemy in 0..15 {
        cases.push((
            0,
            2,
            -1,
            enemy,
            "versus-enemy".to_owned(),
            s(fixture(), &format!("/selection/enemies/{enemy}")).to_owned(),
        ));
    }
    for sex in 0..2 {
        for portrait in 0..29 {
            let (stage, career) = match portrait {
                25 => (1, -1),
                26 => (2, -1),
                27 => (4, -1),
                28 => (6, -1),
                career => (6, career as i16),
            };
            cases.push((
                sex,
                stage,
                career,
                0,
                "versus-player".to_owned(),
                s(fixture(), &format!("/selection/players/{sex}/{portrait}")).to_owned(),
            ));
        }
    }
    for side in 0..2 {
        cases.push((
            0,
            2,
            -1,
            0,
            format!("versus-door-{side}"),
            s(fixture(), &format!("/selection/doors/{side}")).to_owned(),
        ));
    }
    let mut seen = BTreeSet::new();
    for (sex, stage, career, enemy, id, resource) in cases {
        // Construct valid controlled domain inputs, including a supported
        // mission target for each enemy. This exhausts the resource selector;
        // it does not claim every combination occurred in a natural playthrough.
        let mut input = template.input.clone();
        input.sex = sex;
        input.stage = stage;
        input.career = career;
        input.mission_kind = 2;
        input.mission_target = enemy + 2;
        let mut rng = ReplayRng::new(42);
        let mut game = BattleGame::new(
            input,
            template.persistent.clone(),
            &template.rules,
            &mut rng,
        )
        .unwrap();
        approach_closed_doors(&mut game, &mut rng);
        let mut frame = compose_game(&game);
        let mut sprite = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == id)
            .unwrap()
            .clone();
        assert_eq!(sprite.resource_id, resource, "actual VS resource selection");
        // Isolate the complete selected bitmap, including pixels normally
        // clipped by the right door's one-pixel overflow at screen x=640.
        sprite.x = 0;
        sprite.y = 0;
        frame.sprites = vec![sprite];
        frame.fills.clear();
        let mut expected = blank();
        original_blit(&mut expected, &resource, 0, 0);
        assert_pixels(&resource, &rendered(frame), &expected);
        seen.insert(resource);
    }
    assert_eq!(seen.len(), 75);
    assert_eq!(
        seen,
        fixture()["images"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    );
}
