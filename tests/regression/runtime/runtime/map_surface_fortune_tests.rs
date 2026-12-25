use virtual_life_2d::pixels::PixelCanvas;
// A controlled native save reaches the real fortune questionnaire on the
// final school turn. No presentation profile, cue, or cache is injected.
use super::map_surface_schedule_tests::{catalogs, read, ready, reply, request};
use super::*;

fn app() -> App {
    let mut catalogs = catalogs();
    catalogs["manifest"]["_nativeFortune"] = read("assets/catalog/native-fortune.json");
    let mut content = catalogs["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        content[key] = catalogs[key].clone();
    }
    let mut session = GameSession::from_content(content).unwrap();
    // Start one original RNG transition after seed 55. The native load now
    // takes the deterministic entry link after eight decoration draws, so
    // this keeps the test on the same single-question fortune record 48.
    session.initialize_rng(14_301_726);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PlatformEvents>()
        .init_resource::<PlatformRequests>()
        .add_plugins(GamePlugin::<PixelCanvas>::default());
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        host.init_sent = true;
        host.catalogs = catalogs;
        host.snapshot = serde_json::to_value(session.snapshot()).unwrap();
        host.session = Some(session);
        host.test_clock = true;
        host.ui.pointer = (-1, -1);
    }
    app.update();
    ready(&mut app);
    app
}

fn has_control(app: &App, id: &str) -> bool {
    app.world()
        .resource::<CurrentScene>()
        .0
        .controls
        .iter()
        .any(|control| control.id == id && control.enabled)
}

fn activate(app: &mut App, id: &str) {
    let frame = &app.world().resource::<CurrentScene>().0;
    let action = frame
        .controls
        .iter()
        .find(|control| control.id == id && control.enabled)
        .unwrap_or_else(|| panic!("missing enabled control {id} in {}", frame.key))
        .action
        .clone();
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(action);
    app.update();
    ready(app);
}

fn game(app: &mut App, command: Value) {
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Game(command));
    app.update();
    ready(app);
    let host = app.world().resource::<GameHost>();
    assert!(host.ui.profile["_nativeError"].is_null(), "{}", host.notice);
}

fn tick(app: &mut App, milliseconds: u32) {
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(milliseconds);
    app.update();
    ready(app);
}

fn cells(cache: &MapTerrainState) -> Vec<(i32, i32)> {
    cache
        .slots
        .iter()
        .flatten()
        .map(|slot| (slot.row, slot.column))
        .collect()
}

fn native_payload() -> String {
    let source = read("tests/fixtures/original-save.json");
    let case = source["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "stage-2")
        .unwrap();
    let hex = case["bytesHex"].as_str().unwrap();
    let mut bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap())
        .collect();
    assert_eq!(bytes.len(), 7980);
    // The initial state is explicitly controlled, not a natural playthrough.
    // Subsequent fortune and stage effects are produced by public commands.
    for offset in [0x84, 0x86] {
        bytes[offset..offset + 2].copy_from_slice(&14i16.to_le_bytes());
    }
    for offset in [0xc4, 0x104, 0x108] {
        bytes[offset..offset + 4].copy_from_slice(&0i32.to_le_bytes());
    }
    let maps = read("assets/catalog/maps.json");
    let map = maps["maps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|map| map["id"] == "park")
        .unwrap();
    let chip = &map["chips"][15];
    assert_eq!(
        (
            chip["row"].as_i64().unwrap(),
            chip["column"].as_i64().unwrap()
        ),
        (17, 8)
    );
    assert_eq!(chip["next"], json!([{"row":16,"column":9}]));
    let section = &map["legacySections"]["Chip_17_8"];
    let fields = [
        "Event",
        "NextChip1Row",
        "NextChip1Column",
        "NextChip2Row",
        "NextChip2Column",
        "Map1Row",
        "Map2Row",
        "Map3Row",
        "Map4Row",
        "Map1Column",
        "Map2Column",
        "Map3Column",
        "Map4Column",
    ];
    for (index, field) in fields.into_iter().enumerate() {
        let value = section[field]["signed"][0].as_i64().unwrap() as i32;
        bytes[0xd0 + index * 4..0xd4 + index * 4].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, field) in [(0x110, "row"), (0x114, "column")] {
        bytes[offset..offset + 4]
            .copy_from_slice(&(chip[field].as_i64().unwrap() as i32).to_le_bytes());
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn fortune_result_keeps_the_old_route_cache_until_birthday_and_departure_finish() {
    let mut app = app();
    activate(&mut app, "menu-1");
    let list = request(&app, "listSaves");
    reply(
        &mut app,
        list.id,
        "listSaves",
        json!({"slots":(0..8).map(|index|
        json!({"slot":format!("native-{index}"),"occupied":index==0,"valid":index==0,"token":"fortune-fixture"})).collect::<Vec<_>>(),
        "legacy":[],"legacyAutosave":null}),
    );
    ready(&mut app);
    activate(&mut app, "load-selected");
    activate(&mut app, "native-confirm-yes");
    app.update();
    let load = request(&app, "load");
    reply(
        &mut app,
        load.id,
        "load",
        json!({"payload":native_payload()}),
    );
    ready(&mut app);
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.snapshot["mapId"], "park");
        assert_eq!(host.snapshot["tileId"], 15);
        assert_eq!(host.snapshot["life"]["stageTurn"], 14);
        assert_eq!(
            cells(&host.ui.runtime.terrain),
            [(1, 1), (2, 1), (1, 0), (2, 0)]
        );
    }
    for _ in 0..40 {
        if !presentation::sequence_active(&app.world().resource::<GameHost>().ui) {
            break;
        }
        tick(&mut app, 100);
    }
    assert!(!presentation::sequence_active(
        &app.world().resource::<GameHost>().ui
    ));
    game(&mut app, json!({"type":"cheat","code":"workstar"}));
    game(&mut app, json!({"type":"rollDice","value":1}));
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.snapshot["tileId"], 13);
        assert_eq!(host.snapshot["nativeView"]["kind"], "fortune");
        assert_eq!(
            host.snapshot["nativeView"]["recordId"], 48,
            "the native entry link must consume no RNG draw"
        );
        assert_eq!(host.snapshot["nativeView"]["questionCount"], 1);
    }
    for _ in 0..240 {
        if has_control(&app, "fortune-intro") {
            break;
        }
        tick(&mut app, 16);
    }
    assert!(has_control(&app, "fortune-intro"));
    let old = app
        .world()
        .resource::<GameHost>()
        .ui
        .runtime
        .terrain
        .clone();
    assert_eq!(old.map_id, "park");
    assert_eq!(
        cells(&old),
        [(1, 1), (2, 1), (1, 0), (2, 0), (0, 0), (0, 1)],
        "the real one-step route must retain the six native resident surfaces"
    );
    activate(&mut app, "fortune-intro");
    // The displayed initial selection is zero, so the form's Enter action
    // submits it directly. The final explanation owns its real continue action.
    activate(&mut app, "fortune-answer");
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["nativeView"]["phase"],
        "explanation"
    );
    activate(&mut app, "fortune-continue");
    for _ in 0..8 {
        if has_control(&app, "fortune-result-continue") {
            break;
        }
        tick(&mut app, 1);
    }
    assert!(has_control(&app, "fortune-result-continue"));
    let settled;
    let held_sequence;
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(
            host.snapshot["mapId"], "study",
            "the domain is already in the next stage"
        );
        assert_eq!(host.snapshot["life"]["stage"], 3);
        assert_eq!(host.ui.runtime.terrain, old);
        assert_eq!(host.ui.runtime.map.map_id, "park");
        assert_eq!(host.ui.runtime.map.load_serial, old.load_serial);
        let cues = &host.ui.runtime.sequence.as_ref().unwrap().cues;
        assert_eq!(
            cues.iter().map(|cue| cue.kind.as_str()).collect::<Vec<_>>(),
            ["zoom-leave", "birthday", "light-leave"]
        );
        for cue in cues {
            assert_eq!(cue.data["snapshot"]["mapId"], "park");
        }
        settled = host.session.as_ref().unwrap().save();
        held_sequence = serde_json::to_value(&host.ui.runtime.sequence).unwrap();
    }
    for milliseconds in [0, 1, 1000, 2000] {
        tick(&mut app, milliseconds);
        assert!(has_control(&app, "fortune-result-continue"));
        let host = app.world().resource::<GameHost>();
        assert_eq!(
            host.ui.runtime.terrain, old,
            "a full-screen result must not prepare the settled next map"
        );
        assert_eq!(host.ui.runtime.map.map_id, "park");
        assert_eq!(host.ui.runtime.map.load_serial, old.load_serial);
        assert_eq!(
            serde_json::to_value(&host.ui.runtime.sequence).unwrap(),
            held_sequence
        );
        assert_eq!(host.session.as_ref().unwrap().save(), settled);
    }
    activate(&mut app, "fortune-result-continue");
    let mut seen = Vec::new();
    for _ in 0..180 {
        let kind = {
            let host = app.world().resource::<GameHost>();
            let Some(cue) = host
                .ui
                .runtime
                .sequence
                .as_ref()
                .and_then(|sequence| sequence.cues.front())
            else {
                break;
            };
            assert_eq!(
                host.ui.runtime.terrain, old,
                "{} must retain the old route's construction indices",
                cue.kind
            );
            assert_eq!(host.ui.runtime.map.map_id, "park");
            cue.kind.clone()
        };
        if seen.last() != Some(&kind) {
            seen.push(kind.clone());
        }
        if kind == "birthday" {
            activate(&mut app, "native-presentation-continue");
        } else {
            tick(&mut app, 16);
        }
    }
    assert_eq!(seen, ["zoom-leave", "birthday", "light-leave"]);
    let host = app.world().resource::<GameHost>();
    assert!(!presentation::sequence_active(&host.ui));
    assert_eq!(host.ui.runtime.terrain.map_id, "study");
    assert_ne!(host.ui.runtime.terrain.load_serial, old.load_serial);
    assert_eq!(
        cells(&host.ui.runtime.terrain),
        [(0, 0), (1, 0), (0, 1), (1, 1)]
    );
    assert_eq!(host.ui.runtime.map.map_id, "study");
    assert_eq!(
        host.ui.runtime.map.load_serial,
        host.ui.runtime.terrain.load_serial
    );
    assert_eq!(
        host.session.as_ref().unwrap().save(),
        settled,
        "queued presentation must not replay domain work"
    );
}
