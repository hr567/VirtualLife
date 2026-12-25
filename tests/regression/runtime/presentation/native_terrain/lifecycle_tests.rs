use super::*;

fn content() -> SceneContent<'static> {
    static CONTENT: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (manifest, maps, rules) = CONTENT.get_or_init(|| {
        (
            serde_json::from_str(include_str!("../../../../../framework/data/manifest.json"))
                .unwrap(),
            serde_json::from_str(include_str!(
                "../../../../../framework/data/catalog/maps.json"
            ))
            .unwrap(),
            serde_json::from_str(include_str!(
                "../../../../../framework/data/catalog/rules.json"
            ))
            .unwrap(),
        )
    });
    SceneContent {
        manifest,
        maps,
        rules,
    }
}

fn parked() -> Value {
    // The same controlled decoder-accepted character as the browser probe.
    // Original GDI maps park source162 to197 before HUD, but215 afterward.
    json!({"phase":"playing","mapId":"park","tileId":1,"mapFacing":0,
        "player":{"name":"构造顺序","sex":"female"},"life":{"stage":2,"profession":15},
        "stats":{"hp":100,"maxHp":100},"mapDecorations":{"loadSerial":7},
        "pending":null,"scene":null,"lastSeq":3,"revision":4})
}

fn destination(cache: &MapTerrainState, row: i32, column: i32, source: u8) -> u8 {
    let slot = cache
        .slots
        .iter()
        .flatten()
        .find(|slot| slot.row == row && slot.column == column)
        .unwrap();
    index_map(slot.index_map)
        .iter()
        .find(|pair| pair[0] == source)
        .map_or(source, |pair| pair[1])
}

fn native(c: &SceneContent<'_>, snapshot: &Value) -> PresentationState {
    let mut ui = PresentationState {
        screen: Screen::Game,
        ..Default::default()
    };
    super::super::start_native_load(&mut ui, snapshot);
    prepare(c, snapshot, &mut ui);
    ui
}

#[test]
fn native_ingress_preserves_initial_hits_and_actor_only_misses_through_hud_and_overlays() {
    let c = content();
    let snapshot = parked();
    let mut ui = native(&c, &snapshot);
    let expected = vec![(1, 1), (0, 1), (1, 0), (0, 0)];
    assert_eq!(
        ui.runtime
            .terrain
            .slots
            .iter()
            .flatten()
            .map(|slot| (slot.row, slot.column))
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        destination(&ui.runtime.terrain, 1, 1, 162),
        37,
        "the initial hit retains its loading-phase GDI index"
    );
    assert_eq!(
        destination(&ui.runtime.terrain, 0, 0, 162),
        197,
        "the restored-position miss precedes the HUD"
    );
    let native = ui.runtime.terrain.clone();
    ui.runtime.sequence = None;
    for screen in [
        Screen::Game,
        Screen::MapOverview,
        Screen::Options,
        Screen::Saves,
        Screen::Help,
        Screen::Game,
    ] {
        ui.screen = screen;
        prepare(&c, &snapshot, &mut ui);
        assert_eq!(
            ui.runtime.terrain, native,
            "{screen:?} must not reconstruct resident surfaces"
        );
    }
    let frame = super::super::compose(&c, &snapshot, &ui);
    let terrain = frame
        .sprites
        .iter()
        .find(|sprite| sprite.resource_id == "cd/data/map/park/park.m00")
        .unwrap();
    assert!(terrain.index_map.contains(&[162, 197]));
    assert!(
        frame
            .palette_sections
            .iter()
            .any(|(_, first, last)| (*first, *last) == (202, 221))
    );
    for slot in native.slots.iter().flatten() {
        assert!(frame.required_resources.contains(&format!(
            "cd/data/map/park/park.m{}{}",
            slot.row, slot.column
        )));
    }
}

#[test]
fn same_map_reload_reconstructs_surfaces_but_an_actor_change_alone_retains_them() {
    let c = content();
    let snapshot = parked();
    let mut ui = native(&c, &snapshot);
    ui.runtime.sequence = None;
    let old = ui.runtime.terrain.clone();
    let mut changed = snapshot.clone();
    changed["life"]["profession"] = json!(16);
    prepare(&c, &changed, &mut ui);
    assert_eq!(ui.runtime.terrain, old);
    changed = snapshot.clone();
    changed["mapDecorations"]["loadSerial"] = json!(8);
    prepare(&c, &changed, &mut ui);
    assert_eq!(destination(&ui.runtime.terrain, 1, 1, 162), 37);
    assert_eq!(
        destination(&ui.runtime.terrain, 0, 0, 162),
        215,
        "ready-map relocation uses the installed portrait"
    );
    assert_eq!(ui.runtime.terrain.load_serial, 8);
}

#[test]
fn dice_prefetches_its_whole_ordered_route_once_before_later_character_effects() {
    let c = content();
    let mut before = parked();
    before["tileId"] = json!(20);
    let mut ui = native(&c, &before);
    ui.runtime.sequence = None;
    let old = ui.runtime.terrain.clone();
    let mut after = before.clone();
    after["tileId"] = json!(29);
    after["life"]["profession"] = json!(16);
    // Controlled presentation route spanning several source MMI backgrounds.
    // The core's public-command tests separately prove where this full path
    // comes from before a passing activity can pause gameplay.
    let effects = vec![
        json!({"type":"diceRolled","rolled":8,"fromTileId":20,"plannedTiles":[0,15,29]}),
        json!({"type":"careerChanged","beforeCareer":15,"afterCareer":16,"beforeContext":before,"afterContext":after}),
    ];
    super::super::accept_response(&c, &before, &after, &effects, &mut ui);
    let frames = ui.runtime.sequence.as_ref().unwrap().cues[0]
        .motion
        .as_ref()
        .unwrap()
        .frames
        .len();
    for _ in 0..frames {
        super::super::events::update(&c, &mut ui, 1);
        assert_eq!(
            ui.runtime.terrain, old,
            "no cache request before the last dice image is displayed"
        );
    }
    super::super::events::update(&c, &mut ui, 1);
    assert_eq!(
        ui.runtime.sequence.as_ref().unwrap().cues[0].kind,
        "career-transformation"
    );
    let loaded = ui.runtime.terrain.clone();
    assert_ne!(loaded, old);
    assert_eq!(
        destination(&loaded, 0, 0, 162),
        215,
        "all route misses use the pre-transformation ready palette"
    );
    assert_eq!(
        destination(&loaded, 2, 0, 162),
        215,
        "a later segment is already resident before the intermediate effect"
    );
    assert_eq!(
        destination(&loaded, 1, 1, 162),
        37,
        "initial hits must keep their construction index"
    );
    while ui.runtime.sequence.is_some() {
        super::super::events::update(&c, &mut ui, 1);
        assert_eq!(
            ui.runtime.terrain, loaded,
            "changing the shared palette must not run another route request"
        );
    }
    prepare(&c, &after, &mut ui);
    assert_eq!(ui.runtime.terrain, loaded);
}

#[test]
fn covered_result_keeps_the_older_departure_map_and_its_surface_history() {
    let c = content();
    let old = parked();
    let mut ui = native(&c, &old);
    ui.runtime.sequence = None;
    let resident = ui.runtime.terrain.clone();
    let mut next = old.clone();
    next["mapId"] = json!("study");
    next["tileId"] = json!(8);
    next["life"]["stage"] = json!(3);
    next["life"]["profession"] = json!(-1);
    next["mapDecorations"]["loadSerial"] = json!(8);
    super::super::accept_response(
        &c,
        &old,
        &next,
        &[
            json!({"type":"birthday","context":old,"resource":"install/bmp/pm06a010.bmp"}),
            json!({"type":"mapDeparture","context":old}),
            json!({"type":"stageChanged","afterContext":next}),
        ],
        &mut ui,
    );
    // A fortune result remains on screen after the domain has settled its
    // turn. Its queued birthday/departure still owns the previous map.
    ui.profile["_nativeFortune"] = json!({"phase":"result","elapsed":0});
    let clock = ui.runtime.map.clock;
    prepare(&c, &next, &mut ui);
    super::super::clocks::update_presentation(&c, &next, &mut ui, 100);
    assert_eq!(ui.runtime.terrain, resident);
    assert_eq!(ui.runtime.map.map_id, "park");
    assert_eq!(ui.runtime.map.clock, clock + 100);
    ui.profile["_nativeFortune"] = Value::Null;
    super::super::events::advance(&mut ui);
    assert_eq!(
        ui.runtime.sequence.as_ref().unwrap().cues[0].kind,
        "light-leave"
    );
    for _ in 0..33 {
        super::super::events::update(&c, &mut ui, 1);
        assert_eq!(ui.runtime.terrain, resident);
    }
    super::super::events::update(&c, &mut ui, 1);
    assert!(ui.runtime.sequence.is_none());
    prepare(&c, &next, &mut ui);
    assert_eq!(ui.runtime.terrain.map_id, "study");
    assert_eq!(ui.runtime.terrain.load_serial, 8);
}

#[test]
fn transformation_retains_old_portrait_palette_through_its_last_flip() {
    let c = content();
    let mut before = parked();
    before["life"] = json!({"stage":6,"profession":0});
    before["player"]["sex"] = json!("male");
    let mut after = before.clone();
    after["life"]["profession"] = json!(1);
    let mut ui = native(&c, &before);
    ui.runtime.sequence = None;
    super::super::accept_response(
        &c,
        &before,
        &after,
        &[
            json!({"type":"careerChanged","beforeCareer":0,"afterCareer":1,"beforeContext":before,"afterContext":after}),
        ],
        &mut ui,
    );
    let cache = ui.runtime.terrain.clone();
    let old_face = c.resolve(c.rules["characters"]["portraits"][6].as_str().unwrap());
    let new_face = c.resolve(c.rules["characters"]["portraits"][7].as_str().unwrap());
    assert_ne!(old_face, new_face);
    for frame in [0, 1, 35, 36, 72, 73] {
        ui.runtime.sequence.as_mut().unwrap().cues[0].frame = frame;
        prepare(&c, &after, &mut ui);
        let scene = super::super::compose(&c, &after, &ui);
        let face = scene
            .palette_sections
            .iter()
            .rev()
            .find(|(_, a, b)| (*a, *b) == (202, 221))
            .unwrap();
        assert_eq!(face.0, old_face, "cue{frame} still precedes 00419CBE");
        let hud = scene
            .palette_sections
            .iter()
            .rev()
            .find(|(_, a, b)| (*a, *b) == (222, 254))
            .unwrap();
        assert_eq!(
            hud.0,
            if frame == 0 {
                "install/bmp/pm06a010.bmp"
            } else {
                "install/ani/light03.flc"
            }
        );
        assert_eq!(ui.runtime.terrain, cache);
    }
    ui.runtime.sequence = None;
    prepare(&c, &after, &mut ui);
    let scene = super::super::compose(&c, &after, &ui);
    assert_eq!(
        scene
            .palette_sections
            .iter()
            .rev()
            .find(|(_, a, b)| (*a, *b) == (202, 221))
            .unwrap()
            .0,
        new_face
    );
}
