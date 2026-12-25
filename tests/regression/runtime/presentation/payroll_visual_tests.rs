//! Isolated presentation regressions. Original retained calls/frames supply
//! the expected submissions, delays and map-draw boundaries; product steps do
//! not supply the oracle. These are not a natural gameplay-route proof.
use super::*;
use crate::pixels::{ImageBank, PixelCanvas};
use std::{path::PathBuf, sync::OnceLock};

const COUNTER: &str = "install/ani/pm0ka03.flc";
const PANELS: [&str; 3] = [
    "install/bmp/pm0ka01.bmp",
    "install/bmp/pm0kb01.bmp",
    "install/bmp/pm0kc01.bmp",
];
const ANIMATIONS: [&str; 3] = [
    "install/ani/pm0ka02.flc",
    "install/ani/pm0kb02.flc",
    "install/ani/pm0kc03.flc",
];
const CASES: [&str; 3] = [
    "salary-stable-career0-rank1",
    "promotion-career0-rank1-to2",
    "demotion-career0-rank2-to1",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}
fn content() -> SceneContent<'static> {
    static DATA: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = DATA.get_or_init(|| {
        (
            read("assets/manifest.json"),
            read("assets/catalog/maps.json"),
            read("assets/catalog/rules.json"),
        )
    });
    SceneContent {
        manifest,
        maps,
        rules,
    }
}
fn original(mode: usize) -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    let data = DATA.get_or_init(|| read("tests/fixtures/original-payroll-audio.json"));
    data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["case"]["name"] == CASES[mode])
        .unwrap()
}
fn phase(mode: usize) -> &'static Value {
    original(mode)["phases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|phase| phase["kind"] == "payroll" && phase["mode"] == mode)
        .unwrap()
}
fn front(ui: &PresentationState) -> &NativeCue {
    ui.runtime.sequence.as_ref().unwrap().cues.front().unwrap()
}
fn draw_marker(ui: &PresentationState) -> Value {
    // Every observed Update in this suite crosses at most one native submit.
    // Include the completed FPS bucket to distinguish its natural reset.
    json!([
        ui.runtime.map.last_draw_clock,
        ui.profile["_fpsFrames"],
        ui.profile["_fps"]
    ])
}
fn advance(c: &SceneContent<'_>, snapshot: &Value, ui: &mut PresentationState, dt: u32) -> usize {
    let marker = draw_marker(ui);
    update_presentation(c, snapshot, ui, dt);
    usize::from(draw_marker(ui) != marker)
}
fn start(mode: usize, map_id: &str) -> (Value, PresentationState, usize) {
    let case = &original(mode)["case"];
    let c = content();
    let map = c.maps["maps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|map| map["id"] == map_id)
        .unwrap();
    let chips = map["chips"].as_array().unwrap();
    let tile = if map_id == "social" {
        98
    } else {
        assert_eq!(map["startIsDeclaredMapEntry"], true);
        chips
            .iter()
            .position(|chip| {
                chip["row"] == map["start"]["row"] && chip["column"] == map["start"]["column"]
            })
            .expect("the declared map entry must identify a real chip")
    };
    let chip = chips
        .get(tile)
        .expect("the isolated presentation must start on a valid map chip");
    assert!(chip["row"].as_i64().is_some() && chip["column"].as_i64().is_some());
    let before = json!({"lastSeq":42,"revision":42,"phase":"playing","mapId":map_id,"tileId":tile,
        "mapFacing":2,"player":{"name":"工资视觉边界","sex":"male"},
        "stats":{"money":9000,"hp":100,"maxHp":100,"experience":140},
        "life":{"stage":6,"profession":0,"professionLevel":case["rank"],"lifeLevel":1,"year":2022},
        "spirits":{"active":0,"positions":[{"column":10,"row":10}]},
        "mapDecorations":{"loadSerial":1,"delaysMs":[0,0,0,0]},"pending":null,"scene":null});
    let mut after = before.clone();
    after["lastSeq"] = json!(43);
    after["revision"] = json!(43);
    after["stats"]["money"] = json!(9900);
    after["life"]["professionLevel"] = case["finalRank"].clone();
    let event = json!({"type":"payday","career":0,"landed":false,"beforeContext":before,"afterContext":after,
        "outcome":{"previousLevel":case["rank"],"level":case["finalRank"],"mastered":false,
            "salary":900,"spouseSalary":0,"total":900}});
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    // This legal manual viewport includes social's original repeating ACT07.
    // The acient variant separately exercises real palette cycles.
    if map_id == "social" {
        ui.camera = (700, 1700);
        ui.profile["_cameraManual"] = json!(true);
    }
    accept_response(&c, &before, &after, &[event], &mut ui);
    assert!(valid_sequence(&ui));
    let draws = advance(&c, &after, &mut ui, 0);
    (after, ui, draws)
}

/// Replay only the first selected original payroll call. Sleep and same-clock
/// submissions are independent inputs: the extra counter wait is not a submit.
fn replay(
    mode: usize,
    map_id: &str,
    stop: Option<usize>,
    mut observe: impl FnMut(&Value, &PresentationState, &SceneFrame, &Value, usize),
) -> (Value, PresentationState) {
    let c = content();
    let (snapshot, mut ui, mut draws) = start(mode, map_id);
    let domain = snapshot.clone();
    let mut entered = false;
    let mut submitted = false;
    let mut advanced_since_submit = true;
    for call in original(mode)["calls"].as_array().unwrap() {
        if call["kind"] == "phaseEntry"
            && call["phase"]["kind"] == "payroll"
            && call["phase"]["mode"] == mode
        {
            entered = true;
            continue;
        }
        if !entered {
            continue;
        }
        if call["kind"] == "phaseReturn" && call["phase"]["kind"] == "payroll" {
            break;
        }
        if call["kind"] == "Sleep" {
            draws += advance(
                &c,
                &snapshot,
                &mut ui,
                call["milliseconds"].as_u64().unwrap().try_into().unwrap(),
            );
            advanced_since_submit = true;
        } else if call["kind"] == "submitFrame" {
            if submitted && !advanced_since_submit {
                draws += advance(&c, &snapshot, &mut ui, 0);
            }
            let expected = &call["frame"];
            let state = serde_json::to_value(&ui).unwrap();
            let frame = compose(&c, &snapshot, &ui);
            assert_eq!(
                serde_json::to_value(&ui).unwrap(),
                state,
                "pure compose must not migrate or advance saved state"
            );
            assert_eq!(snapshot, domain);
            assert_eq!(snapshot["stats"]["money"], 9900);
            assert_eq!(
                frame
                    .texts
                    .iter()
                    .find(|text| text.id == "money")
                    .unwrap()
                    .text,
                "9000"
            );
            observe(&snapshot, &ui, &frame, expected, draws);
            draws = 0;
            submitted = true;
            advanced_since_submit = false;
            if stop == Some(expected["index"].as_u64().unwrap() as usize) {
                return (snapshot, ui);
            }
        }
    }
    assert!(stop.is_none(), "requested original submit was not reached");
    (snapshot, ui)
}
fn payroll_pixels(mut frame: SceneFrame) -> Vec<u8> {
    // Isolate the real payroll resources. Map stability and text are asserted
    // separately, so missing map/font decoding cannot hide a changed counter.
    frame
        .sprites
        .retain(|sprite| sprite.id.starts_with("payroll-"));
    frame.texts.clear();
    frame.fills.clear();
    frame.palette = None;
    frame.palette_sections.clear();
    frame.palette_rgba = None;
    frame.palette_overrides.clear();
    let c = content();
    let mut bank = ImageBank::default();
    for sprite in &frame.sprites {
        let hash = c.manifest["resources"][&sprite.resource_id]["sha256"]
            .as_str()
            .unwrap();
        let object = c.manifest["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|object| object["sha256"] == hash)
            .unwrap();
        bank.insert(
            sprite.resource_id.clone(),
            virtual_life_integration::read(root().join(object["path"].as_str().unwrap())).unwrap(),
        );
    }
    let mut canvas = PixelCanvas::default();
    canvas.compose(&frame, &mut bank);
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
    canvas.rgba
}
fn visual(frame: &SceneFrame) -> Value {
    // All actual visual state is retained, including panel/map text and HUD;
    // only the independently drawn bounce animation and translation are taken
    // out so the captured base can be compared in its original coordinates.
    let mut frame = frame.clone();
    frame.sprites.retain(|sprite| sprite.id != "payroll-bounce");
    json!({"sprites":frame.sprites,"texts":frame.texts,"fills":frame.fills,
        "palette":frame.palette,"paletteSections":frame.palette_sections,"paletteRgba":frame.palette_rgba,
        "paletteOverrides":frame.palette_overrides,"colorScale":frame.color_scale,"transform":frame.transform,
        "video":frame.video,"summary":frame.summary})
}
fn map_display(ui: &PresentationState) -> Value {
    let mut value = serde_json::to_value(&ui.runtime.map).unwrap();
    value.as_object_mut().unwrap().remove("clock");
    value
}
fn assert_panel_only(frame: &SceneFrame, panel: &str) {
    let sprites: Vec<_> = frame
        .sprites
        .iter()
        .filter(|sprite| sprite.id.starts_with("payroll-"))
        .collect();
    assert_eq!(
        sprites.len(),
        1,
        "postfall must submit its panel before capture, without the fallen bitmap or bounce animation"
    );
    assert_eq!(sprites[0].resource_id, panel);
}

#[test]
fn loaded_walk_keeps_the_landed_pose_until_the_payroll_return_and_countdown_finish() {
    let c = content();
    let mut ui = PresentationState {
        screen: Screen::Game,
        camera: (1096, 1328),
        ..Default::default()
    };
    let before = json!({"lastSeq":1,"phase":"playing","mapId":"social","tileId":103,"mapFacing":2,
        "player":{"sex":"male"},"life":{"stage":6,"profession":4,"professionLevel":1},
        "stats":{"money":10000,"hp":400,"maxHp":400},"pending":null});
    let mut landing = before.clone();
    landing["tileId"] = json!(98);
    let mut credited = landing.clone();
    credited["stats"]["money"] = json!(11800);
    let mut settled = credited.clone();
    settled["stats"]["money"] = json!(16520);
    settled["lastSeq"] = json!(2);
    accept_response(
        &c,
        &before,
        &settled,
        &[
            json!({"type":"moved","landed":true,"fromTileId":103,"tiles":[98],"fromFacing":2,
            "facing":2,"context":before}),
            json!({"type":"payday","landed":true,"career":4,"beforeContext":landing,
            "afterContext":credited,"returnContext":settled,"outcome":{"previousLevel":1,
            "level":1,"salary":1800,"spouseSalary":0,"total":1800}}),
            json!({"type":"lifeNotice","index":0,"context":settled}),
        ],
        &mut ui,
    );
    assert!(valid_sequence(&ui));

    for index in 0..24 {
        update_presentation(&c, &settled, &mut ui, 25);
        let frame = compose(&c, &settled, &ui);
        let actor = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "map-player")
            .unwrap();
        assert_eq!((actor.x, actor.y, actor.frame), (220, 96, index));
    }
    update_presentation(&c, &settled, &mut ui, 25);
    assert_eq!(front(&ui).kind, "payroll");
    assert_eq!(ui.camera, (1164, 1292));
    let saved: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    let actor_and_balance = |ui: &PresentationState, expected_pose, expected_balance| {
        let frame = compose(&c, &settled, ui);
        let actor = frame
            .sprites
            .iter()
            .find(|sprite| sprite.id == "map-player")
            .unwrap();
        assert_eq!((actor.x, actor.y, actor.frame), (220, 96, expected_pose));
        assert_eq!(
            frame
                .texts
                .iter()
                .find(|text| text.id == "money")
                .unwrap()
                .text,
            expected_balance
        );
        frame.submission
    };
    actor_and_balance(&saved, 23, "10000");
    for _ in 0..100 {
        if front(&ui).kind != "payroll" {
            break;
        }
        update_presentation(&c, &settled, &mut ui, 1000);
    }
    assert_eq!(front(&ui).kind, "payroll-return");
    assert_eq!(
        actor_and_balance(&ui, 23, "16520"),
        Some(PAYROLL_LANDED_MAP)
    );
    let returning = compose(&c, &settled, &ui);
    finish_payroll_return(&returning, &mut ui);
    assert_eq!(front(&ui).kind, "lifeNotice");
    actor_and_balance(&ui, 23, "16520");
    advance_sequence(&mut ui);
    actor_and_balance(&ui, 0, "16520");
    assert_eq!(ui.camera, (1164, 1292));
}

#[test]
fn payroll_visual_original_map_draws_distinguish_opening_hold_and_capture() {
    for mode in 0..3 {
        let expected_total = original(mode)["calls"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|call| {
                call["kind"] == "controlledMapDraw"
                    && call["submittedFrames"].as_u64().is_some_and(|index| {
                        index >= phase(mode)["firstFrame"].as_u64().unwrap()
                            && index < phase(mode)["nextFrame"].as_u64().unwrap()
                    })
            })
            .count();
        let mut observed_total = 0;
        replay(mode, "social", None, |_, _, _, expected, draws| {
            let index = &expected["index"];
            let native_draws = original(mode)["calls"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|call| {
                    call["kind"] == "controlledMapDraw" && &call["submittedFrames"] == index
                })
                .count();
            assert_eq!(draws, native_draws, "mode {mode}, original submit {index}");
            observed_total += draws;
        });
        assert_eq!(observed_total, expected_total);
    }
}

#[test]
fn payroll_visual_last_counter_keeps_its_pixels_and_map_through_both_original_sleeps() {
    for mode in 0..3 {
        let original = original(mode);
        let last = original["frames"]
            .as_array()
            .unwrap()
            .iter()
            .find(|frame| {
                frame["layers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|layer| layer["resource"] == COUNTER && layer["frame"] == 13)
            })
            .unwrap();
        let index = last["index"].as_u64().unwrap() as usize;
        let next = &original["frames"][index + 1];
        let sleeps: Vec<_> = original["calls"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|call| {
                call["kind"] == "Sleep"
                    && call["at"].as_u64().unwrap() >= last["at"].as_u64().unwrap()
                    && call["at"].as_u64().unwrap() < next["at"].as_u64().unwrap()
            })
            .map(|call| call["milliseconds"].as_u64().unwrap() as u32)
            .collect();
        assert_eq!(sleeps, [25, 500]);
        assert_eq!(
            next["at"].as_u64().unwrap() - last["at"].as_u64().unwrap(),
            525
        );
        let (snapshot, mut ui) = replay(mode, "social", Some(index), |_, _, _, _, _| {});
        let c = content();
        let original_frame = compose(&c, &snapshot, &ui);
        let pixels = payroll_pixels(original_frame.clone());
        let texts = original_frame.texts;
        let map = map_display(&ui);
        let marker = draw_marker(&ui);
        for dt in [sleeps[0] - 1, 1, sleeps[1] - 1] {
            assert_eq!(advance(&c, &snapshot, &mut ui, dt), 0);
            let state = serde_json::to_value(&ui).unwrap();
            let frame = compose(&c, &snapshot, &ui);
            assert_eq!(serde_json::to_value(&ui).unwrap(), state);
            assert_eq!(
                payroll_pixels(frame.clone()),
                pixels,
                "mode {mode}: a fully transparent counter may be omitted, visible pixels may not"
            );
            assert_eq!(frame.texts, texts);
            assert_eq!(map_display(&ui), map);
            assert_eq!(draw_marker(&ui), marker);
        }
        // A save one millisecond before the boundary must not spend another
        // counter frame or restart the full hold. Its first compose is pure.
        let mut restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        assert!(valid_sequence(&restored));
        let saved = serde_json::to_value(&restored).unwrap();
        assert_eq!(payroll_pixels(compose(&c, &snapshot, &restored)), pixels);
        assert_eq!(serde_json::to_value(&restored).unwrap(), saved);
        for lane in [&mut ui, &mut restored] {
            assert_eq!(advance(&c, &snapshot, lane, 1), 1);
            let frame = compose(&c, &snapshot, lane);
            let expected_layer = next["layers"].as_array().unwrap().last().unwrap();
            assert!(frame.sprites.iter().any(|sprite| sprite.resource_id
                == expected_layer["resource"].as_str().unwrap()
                && sprite.x == expected_layer["x"].as_i64().unwrap() as i32
                && sprite.y == expected_layer["y"].as_i64().unwrap() as i32));
        }
        assert_eq!(
            serde_json::to_value(&ui).unwrap(),
            serde_json::to_value(&restored).unwrap()
        );
    }
}

#[test]
fn payroll_visual_original_animation_submissions_keep_only_the_panel_each_mode_drew() {
    for mode in 0..2 {
        let mut submitted = 0;
        replay(mode, "social", None, |_, _, frame, expected, _| {
            let layers = expected["layers"].as_array().unwrap();
            let Some(animation) = layers
                .iter()
                .find(|layer| layer["resource"] == ANIMATIONS[mode])
            else {
                return;
            };
            submitted += 1;
            let sprites: Vec<_> = frame
                .sprites
                .iter()
                .filter(|sprite| sprite.id.starts_with("payroll-"))
                .collect();
            let expected_layers: Vec<_> = layers
                .iter()
                .filter(|layer| layer["kind"] != "map")
                .collect();
            assert_eq!(
                sprites.len(),
                expected_layers.len(),
                "mode {mode}, original submit {}",
                expected["index"]
            );
            for layer in expected_layers {
                let actual = sprites
                    .iter()
                    .find(|sprite| sprite.resource_id == layer["resource"].as_str().unwrap())
                    .unwrap();
                assert_eq!(
                    (actual.x, actual.y),
                    (
                        layer["x"].as_i64().unwrap() as i32,
                        layer["y"].as_i64().unwrap() as i32
                    )
                );
                if let Some(index) = layer["frame"].as_u64() {
                    assert_eq!(actual.frame, index as u32);
                }
            }
            let native_panel = layers.iter().any(|layer| layer["resource"] == PANELS[mode]);
            assert_eq!(
                frame
                    .texts
                    .iter()
                    .any(|text| text.id.starts_with("payroll-")),
                native_panel
            );
            assert!(
                animation["frameCount"].as_u64().unwrap() > animation["frame"].as_u64().unwrap()
            );
        });
        assert!(submitted > 1);
    }
}

#[test]
fn payroll_visual_demotion_submits_postfall_then_reuses_the_complete_capture_until_map_return() {
    let original = original(2);
    let bounce = original["phases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|phase| phase["kind"] == "bounce")
        .unwrap();
    let first = bounce["firstFrame"].as_u64().unwrap() as usize;
    let end = bounce["nextFrame"].as_u64().unwrap() as usize;
    let postfall = &original["frames"][first - 1];
    assert_eq!(postfall["layers"].as_array().unwrap().len(), 2);
    assert_eq!(postfall["layers"][1]["resource"], PANELS[2]);
    for map_id in ["social", "acient"] {
        let (snapshot, mut ui) = replay(2, map_id, Some(first - 1), |_, _, frame, expected, _| {
            if expected["index"] == first - 1 {
                assert_panel_only(frame, PANELS[2]);
            }
        });
        let c = content();
        let captured = visual(&compose(&c, &snapshot, &ui));
        let map = map_display(&ui);
        let map_before = ui.runtime.map.clone();
        let marker = draw_marker(&ui);
        let base_clock = ui.runtime.map.clock;
        assert!(
            compose(&c, &snapshot, &ui)
                .sprites
                .iter()
                .any(|sprite| sprite.id == "spirit-0")
        );
        assert!(
            compose(&c, &snapshot, &ui)
                .sprites
                .iter()
                .any(|sprite| sprite.id == "dice-cannon")
        );
        if map_id == "social" {
            assert!(ui.runtime.map.decorations.iter().any(|item| item.id
                == "map-decoration-Spirit_1"
                && !item.foreground
                && item.repeat
                && item.frames > 1));
            assert!(
                compose(&c, &snapshot, &ui)
                    .sprites
                    .iter()
                    .any(|sprite| sprite.id == "map-decoration-Spirit_1"
                        && (0..640).contains(&sprite.x)
                        && (0..480).contains(&sprite.y)),
                "real ACT07 must be inside this viewport"
            );
        } else {
            assert!(!ui.runtime.map.cycles.is_empty());
        }
        // Positive elapsed time is an independent stress probe, not a claim
        // that the original zero-Sleep blits consumed 301 physical milliseconds.
        let mut sampled_actor = false;
        for expected in &original["frames"].as_array().unwrap()[first..end] {
            assert_eq!(
                advance(&c, &snapshot, &mut ui, 301),
                0,
                "captured bounce must not redraw the map"
            );
            let frame = compose(&c, &snapshot, &ui);
            let capture = &expected["layers"][1];
            assert_eq!(capture["resource"], "controlled-map-capture");
            assert_eq!(frame.offset, (0, capture["y"].as_i64().unwrap() as i32));
            assert_eq!(
                visual(&frame),
                captured,
                "the same complete map, panel and text are translated on every bounce"
            );
            assert_eq!(map_display(&ui), map);
            assert_eq!(draw_marker(&ui), marker);
            let native_animation = expected["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|layer| layer["kind"] == "animation");
            let actual = frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "payroll-bounce");
            assert_eq!(actual.is_some(), native_animation.is_some());
            if let (Some(actual), Some(native)) = (actual, native_animation) {
                // The fixture marks the explicit seek. With a moving clock,
                // 004585C0 decodes once on every later actor submission.
                let frame_number =
                    (native["frame"].as_u64().unwrap() as u32 + u32::from(sampled_actor)) % 16;
                assert_eq!(
                    (
                        actual.resource_id.as_str(),
                        actual.frame,
                        actual.x + frame.offset.0,
                        actual.y + frame.offset.1
                    ),
                    (
                        native["resource"].as_str().unwrap(),
                        frame_number,
                        native["x"].as_i64().unwrap() as i32,
                        native["y"].as_i64().unwrap() as i32
                    )
                );
                sampled_actor = true;
            }
        }
        assert!(ui.runtime.map.clock > base_clock);
        assert_eq!(
            original["frames"][end]["layers"],
            json!([{"kind":"map","resource":"controlled-map"}])
        );
        assert_eq!(advance(&c, &snapshot, &mut ui, 301), 1);
        let frame = compose(&c, &snapshot, &ui);
        assert_eq!(frame.offset, (0, 0));
        assert!(
            !frame
                .sprites
                .iter()
                .any(|sprite| sprite.id.starts_with("payroll-"))
        );
        assert_ne!(
            map_display(&ui),
            map,
            "return to map must resume the deferred map draw"
        );
        let facing = n(&snapshot, "/mapFacing").clamp(0, 3) as usize;
        assert_ne!(
            ui.runtime.map.spirit_frame(0, facing),
            map_before.spirit_frame(0, facing),
            "the attached spirit is a live map-draw witness"
        );
        assert_ne!(
            (
                ui.runtime.map.cannon_elapsed,
                ui.runtime.map.cannon_animating,
                ui.runtime.map.cannon_frame
            ),
            (
                map_before.cannon_elapsed,
                map_before.cannon_animating,
                map_before.cannon_frame
            )
        );
        if map_id == "social" {
            let current = ui
                .runtime
                .map
                .decorations
                .iter()
                .find(|item| item.id == "map-decoration-Spirit_1")
                .unwrap();
            let previous = map_before
                .decorations
                .iter()
                .find(|item| item.id == current.id)
                .unwrap();
            assert_ne!(
                current.displayed_frame, previous.displayed_frame,
                "the actual repeating decoration resumes only at map return"
            );
        } else {
            assert_ne!(
                serde_json::to_value(&ui.runtime.map.cycles).unwrap(),
                serde_json::to_value(&map_before.cycles).unwrap()
            );
        }
    }
}

// Exact old logical-step input, not a visual oracle. Keep this separate from
// production generation so a new producer cannot silently rewrite the legacy
// continuation being tested. The native fixture supplies the expected output.
fn legacy_demotion_steps() -> Value {
    let mut steps = Vec::new();
    for (top, height) in [
        (224, 0),
        (196, 56),
        (168, 112),
        (140, 168),
        (112, 224),
        (84, 280),
        (56, 336),
        (28, 392),
        (0, 448),
    ] {
        steps.push(json!({"kind":"open","top":top,"height":height,"delayMs":10}));
    }
    steps.push(json!({"kind":"panel","delayMs":500}));
    for frame in 0..14 {
        steps.push(json!({"kind":"counter","frame":frame,"delayMs":25}));
    }
    steps.push(json!({"kind":"panel","delayMs":500}));
    for y in [0, 16, 48, 96, 160, 240] {
        steps.push(json!({"kind":"fall","y":y,"delayMs":0}));
    }
    for (index, offset) in [
        0, -10, -18, -24, -28, -30, -30, -28, -24, -18, -10, 0, -8, -14, -18, -20, -20, -18, -14,
        -8, 0, -5, -8, -9, -8, -5, 0, -3, -4, -3,
    ]
    .into_iter()
    .enumerate()
    {
        let sprite = if index < 16 {
            json!({"frame":index,"x":161,"y":214+offset})
        } else {
            Value::Null
        };
        steps.push(json!({"kind":"bounce","offsetY":offset,"sprite":sprite,"delayMs":0}));
    }
    steps.push(json!({"kind":"map","delayMs":1000}));
    assert_eq!(
        steps.len(),
        62,
        "frozen legacy input shape, not native submit count"
    );
    json!(steps)
}
fn legacy_at(frame: u32) -> (Value, PresentationState) {
    let (snapshot, ui, _) = start(2, "social");
    let mut saved = serde_json::to_value(ui).unwrap();
    let cue = &mut saved["runtime"]["sequence"]["cues"][0];
    cue["data"]["steps"] = legacy_demotion_steps();
    cue["data"]["stepMs"] = json!(0);
    cue["frame"] = json!(frame);
    cue["elapsed_ms"] = json!(1440);
    cue["started"] = json!(true);
    let ui: PresentationState = serde_json::from_value(saved).unwrap();
    assert!(valid_sequence(&ui));
    (snapshot, ui)
}

#[test]
fn payroll_visual_legacy_demotion_before_capture_inserts_only_the_unconsumed_postfall() {
    let c = content();
    let (snapshot, mut ui) = legacy_at(30); // Selected final fall frame, before missing original postfall.
    let saved = serde_json::to_value(&ui).unwrap();
    let old = front(&ui).clone();
    let initial = compose(&c, &snapshot, &ui);
    assert_eq!(
        serde_json::to_value(&ui).unwrap(),
        saved,
        "composition is read-only even for recognized legacy input"
    );
    assert!(
        initial
            .sprites
            .iter()
            .any(|sprite| sprite.id == "payroll-demotion" && sprite.y == 240)
    );
    assert_eq!(advance(&c, &snapshot, &mut ui, 0), 1);
    assert_panel_only(&compose(&c, &snapshot, &ui), PANELS[2]);
    assert_eq!(front(&ui).serial, old.serial);
    assert_eq!(front(&ui).data["payrollOwner"], old.data["payrollOwner"]);
    assert_eq!(front(&ui).elapsed_ms, old.elapsed_ms);
    assert_eq!(
        front(&ui).data["steps"].as_array().unwrap()[..31],
        old.data["steps"].as_array().unwrap()[..31]
    );
    assert_eq!(
        front(&ui).data["steps"].as_array().unwrap().len(),
        old.data["steps"].as_array().unwrap().len() + 1
    );
    let once = front(&ui).data["steps"].clone();
    let mut restored: PresentationState =
        serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
    assert!(valid_sequence(&restored));
    for lane in [&mut ui, &mut restored] {
        assert_eq!(advance(&c, &snapshot, lane, 0), 0);
        assert_eq!(
            front(lane).data["steps"],
            once,
            "restoring the inserted step must not insert it twice"
        );
        let frame = compose(&c, &snapshot, lane);
        assert_eq!(frame.offset, (0, 0));
        assert!(
            frame
                .sprites
                .iter()
                .any(|sprite| sprite.id == "payroll-bounce" && sprite.frame == 0)
        );
    }
    assert_eq!(
        serde_json::to_value(&ui).unwrap(),
        serde_json::to_value(&restored).unwrap()
    );
}

#[test]
fn payroll_visual_legacy_demotion_already_in_bounce_never_replays_the_missing_past() {
    let c = content();
    for frame_index in [31, 45] {
        let (snapshot, mut ui) = legacy_at(frame_index);
        let saved = serde_json::to_value(&ui).unwrap();
        let initial = compose(&c, &snapshot, &ui);
        assert_eq!(serde_json::to_value(&ui).unwrap(), saved);
        let base = visual(&initial);
        let map = map_display(&ui);
        let steps = front(&ui).data["steps"].clone();
        assert_eq!(advance(&c, &snapshot, &mut ui, 301), 0);
        assert_eq!(
            front(&ui).frame,
            frame_index + 1,
            "the already selected bounce is not moved back to postfall"
        );
        assert_eq!(front(&ui).data["steps"], steps);
        let next = compose(&c, &snapshot, &ui);
        assert_eq!(
            next.offset.1,
            steps[(frame_index + 1) as usize]["offsetY"]
                .as_i64()
                .unwrap() as i32
        );
        assert_eq!(visual(&next), base);
        assert_eq!(map_display(&ui), map);
    }
}
