use virtual_life_2d::pixels::PixelCanvas;
// Terrain lifetime at real receive/action/advance/prepare schedule boundaries.
use super::*;
use std::{path::PathBuf, sync::OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(super) fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}

pub(super) fn catalogs() -> Value {
    static CATALOGS: OnceLock<Value> = OnceLock::new();
    CATALOGS
        .get_or_init(|| {
            let mut manifest = read("assets/manifest.json");
            manifest["_objects"] = Value::Object(
                manifest["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|object| (object["sha256"].as_str().unwrap().into(), object.clone()))
                    .collect(),
            );
            manifest["_nativeProfile"] = read("assets/catalog/native-profile.json");
            json!({"manifest":manifest,"maps":read("assets/catalog/maps.json"),
            "rules":read("assets/catalog/rules.json"),"events":read("assets/catalog/events.json"),
            "questionnaires":read("assets/catalog/questionnaires.json")})
        })
        .clone()
}

fn service_assets(app: &mut App) {
    let requests = app
        .world_mut()
        .resource_mut::<PlatformRequests>()
        .0
        .drain(..)
        .collect::<Vec<_>>();
    for request in requests {
        if request.operation != "asset" {
            app.world_mut()
                .resource_mut::<PlatformRequests>()
                .0
                .push_back(request);
            continue;
        }
        let id = request.payload["resourceId"].as_str().unwrap();
        let path = {
            let host = app.world().resource::<GameHost>();
            let hash = host.catalogs["manifest"]["resources"][id]["sha256"]
                .as_str()
                .unwrap();
            host.catalogs["manifest"]["_objects"][hash]["path"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        app.world_mut().resource_mut::<AssetStore>().insert(
            id.into(),
            virtual_life_integration::read(root().join(path)).unwrap(),
        );
    }
}

pub(super) fn ready(app: &mut App) {
    for _ in 0..8 {
        let host = app.world().resource::<GameHost>();
        assert!(host.error.is_none(), "{:?}", host.error);
        if !host.loading {
            return;
        }
        service_assets(app);
        app.update();
    }
    panic!("original scene assets did not become ready");
}

fn app() -> App {
    let catalogs = catalogs();
    let mut content = catalogs["maps"].clone();
    for key in ["rules", "events", "questionnaires"] {
        content[key] = catalogs[key].clone();
    }
    let mut session = GameSession::from_content(content).unwrap();
    assert!(session.send(serde_json::from_value(json!({"type":"newGame","seq":0,
        "profile":{"name":"缓存调度","sex":"male","birthMonth":1,"birthDay":1,"bloodType":"A"},"seed":1})).unwrap()).ok);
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
        host.ui.screen = Screen::Game;
        host.ui.pointer = (-1, -1);
        host.test_clock = true;
        host.notice.clear();
    }
    app.update();
    ready(&mut app);
    app
}

#[test]
fn verified_assets_can_rebuild_the_scene_without_a_loading_frame() {
    let mut app = app();
    let world = app.world_mut();
    let warm = std::mem::take(&mut *world.resource_mut::<AssetStore>());
    world.insert_non_send(crate::CachedAsset(Box::new(move |id| {
        warm.bytes(id).map(|bytes| bytes.to_vec())
    })));
    world.resource_mut::<PlatformRequests>().0.clear();
    app.update();
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert!(!host.loading);
    assert!(app.world().resource::<AssetStore>().revision > 0);
    assert!(
        app.world()
            .resource::<PlatformRequests>()
            .0
            .iter()
            .all(|r| r.operation != "asset")
    );
}

fn ui(app: &mut App, action: UiAction) {
    app.world_mut()
        .resource_mut::<Actions>()
        .0
        .push_back(Action::Ui(action));
    app.update();
}

pub(super) fn request(app: &App, operation: &str) -> crate::PlatformRequest {
    app.world()
        .resource::<PlatformRequests>()
        .0
        .iter()
        .rev()
        .find(|request| request.operation == operation)
        .unwrap_or_else(|| panic!("missing {operation} request"))
        .clone()
}

pub(super) fn reply(app: &mut App, id: u32, operation: &str, value: Value) {
    app.world_mut()
        .resource_mut::<PlatformEvents>()
        .0
        .push_back(PlatformEvent {
            id,
            operation: operation.into(),
            value,
            ..Default::default()
        });
    app.update();
}

/// The original cache oracle uses chip zero as its second native-load request.
/// Change only the original .n2 position record to match that diagnostic input;
/// the normal storage decoder still validates all thirteen original MMI words.
fn native_load_payload() -> String {
    let fixture = read("tests/fixtures/original-save.json");
    let case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "stage-5")
        .unwrap();
    let hex = case["bytesHex"].as_str().unwrap();
    let mut bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect();
    let maps = read("assets/catalog/maps.json");
    let map = maps["maps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|map| map["id"] == "lost")
        .unwrap();
    let chip = &map["chips"][0];
    let section = &map["legacySections"][format!("Chip_{}_{}", chip["row"], chip["column"])];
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
    for (offset, key) in [(0x110, "row"), (0x114, "column")] {
        bytes[offset..offset + 4]
            .copy_from_slice(&(chip[key].as_i64().unwrap() as i32).to_le_bytes());
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn assert_oracle_slots(cache: &MapTerrainState, map_id: &str, label: &str, character: usize) {
    let oracle = read("tests/fixtures/original-map-cache.json");
    let group = oracle["realMapCellSequences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|group| group["mapId"] == map_id)
        .unwrap();
    let step = group["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["label"] == label)
        .unwrap();
    let gdi = read("assets/catalog/native-map-gdi.json");
    assert_eq!(cache.map_id, map_id);
    assert_eq!(step["slots"].as_array().unwrap().len(), cache.slots.len());
    for (slot, expected) in cache.slots.iter().zip(step["slots"].as_array().unwrap()) {
        if expected["filename"].is_null() {
            assert!(
                slot.is_none(),
                "the native oracle leaves this slot empty: {expected}"
            );
        } else {
            let slot = slot.expect("the first prepared frame must commit the resident surface");
            assert_eq!(
                (slot.row, slot.column),
                (
                    expected["row"].as_i64().unwrap() as i32,
                    expected["column"].as_i64().unwrap() as i32
                )
            );
            let expected_map = match expected["constructionContext"].as_str().unwrap() {
                "initial-empty-terrain-time01" => &gdi["maps"][map_id]["initial"],
                "actor-terrain-time01" => &gdi["maps"][map_id]["nativeLoad"][character],
                other => panic!("unexpected construction context: {other}"),
            };
            assert_eq!(
                slot.index_map,
                expected_map.as_u64().unwrap() as usize,
                "{expected}"
            );
        }
    }
}

#[test]
fn native_load_commits_terrain_in_the_first_light_frame_when_advance_is_frozen() {
    let mut app = app();
    ui(&mut app, UiAction::OpenSaves);
    let listed = request(&app, "listSaves");
    reply(
        &mut app,
        listed.id,
        "listSaves",
        json!({"slots":(0..8).map(|index|
        json!({"slot":format!("native-{index}"),"occupied":index==0,"valid":index==0,"token":"fixture"})).collect::<Vec<_>>(),
        "legacy":[],"legacyAutosave":null}),
    );
    ready(&mut app);
    ui(&mut app, UiAction::Load);
    assert!(app.world().resource::<GameHost>().ui.saves.confirm);
    ui(&mut app, UiAction::ConfirmSave);
    app.update();
    let load = request(&app, "load");
    // A nonzero requested delta proves the native-load discard gate is hit.
    app.world_mut().resource_mut::<GameHost>().manual_frame = Some(55);
    reply(
        &mut app,
        load.id,
        "load",
        json!({"payload":native_load_payload()}),
    );
    {
        let host = app.world().resource::<GameHost>();
        assert!(host.error.is_none(), "{:?}", host.error);
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        assert_eq!(host.frame_ms, 0);
        assert_eq!(host.ui.time_ms, 0);
        assert_eq!(host.snapshot["mapId"], "lost");
        assert_eq!(host.snapshot["tileId"], 0);
        let cue = host
            .ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .front()
            .unwrap();
        assert_eq!((cue.kind.as_str(), cue.frame), ("light-enter", 0));
        assert_ne!(cue.data["clockStarted"], true);
        assert_oracle_slots(&host.ui.runtime.terrain, "lost", "native-load-position", 5);
        let gdi = read("assets/catalog/native-map-gdi.json");
        assert_ne!(
            gdi["maps"]["lost"]["nativeLoad"][5], gdi["maps"]["lost"]["ready"][5],
            "the diagnostic must distinguish the two construction phases"
        );
        let frame = &app.world().resource::<CurrentScene>().0;
        assert!(
            frame
                .palette_sections
                .iter()
                .any(
                    |(resource, first, last)| resource == "install/bmp/time01.bmp"
                        && (*first, *last) == (222, 254)
                )
        );
        assert!(
            !frame
                .palette_sections
                .iter()
                .any(|(_, first, last)| (*first, *last) == (202, 221))
        );
    }
    // Resource servicing and test-clock zero must preserve that same first
    // light frame, while prepare_scene has already made the cache persistent.
    let surfaces = app
        .world()
        .resource::<GameHost>()
        .ui
        .runtime
        .terrain
        .clone();
    ready(&mut app);
    app.update();
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.frame_ms, 0);
    assert_eq!(
        host.ui
            .runtime
            .sequence
            .as_ref()
            .unwrap()
            .cues
            .front()
            .unwrap()
            .frame,
        0
    );
    assert_eq!(host.ui.runtime.terrain, surfaces);
}

#[test]
fn starting_a_life_from_profile_clears_same_map_and_load_serial_residents_before_the_movie() {
    let mut app = app();
    let original = app.world().resource::<GameHost>().snapshot.clone();
    for command in [
        json!({"type":"cheat","code":"workstar"}),
        json!({"type":"rollDice","value":8}),
    ] {
        app.world_mut()
            .resource_mut::<Actions>()
            .0
            .push_back(Action::Game(command));
        app.update();
        ready(&mut app);
    }
    // Run the real dice cue to completion so its whole-route request creates
    // noninitial residents. Do not manufacture cache slots or expected maps.
    for _ in 0..180 {
        if app
            .world()
            .resource::<GameHost>()
            .ui
            .runtime
            .terrain
            .slots
            .iter()
            .flatten()
            .any(|slot| slot.column == 0)
        {
            break;
        }
        app.world_mut().resource_mut::<GameHost>().manual_frame = Some(16);
        app.update();
        ready(&mut app);
    }
    {
        let host = app.world().resource::<GameHost>();
        assert!(
            host.ui
                .runtime
                .terrain
                .slots
                .iter()
                .flatten()
                .any(|slot| slot.column == 0),
            "the real route must populate cells outside the four starting residents"
        );
        assert_eq!(host.ui.runtime.terrain.load_serial, 1);
        assert!(host.ui.runtime.map.clock > 0);
    }
    ui(&mut app, UiAction::MainMenu);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        // Explicit diagnostic precondition: retained old residents while the
        // public StartGame command is processed from Profile. NewProfile itself
        // clears all presentation state and cannot expose retained residents.
        host.set_screen(Screen::Profile);
        host.ui.profile =
            json!({"name":"第二人生","sex":"male","birthMonth":1,"birthDay":1,"bloodType":"A"});
        assert!(
            host.ui
                .runtime
                .terrain
                .slots
                .iter()
                .flatten()
                .any(|slot| slot.column == 0)
        );
        assert_eq!(host.ui.runtime.terrain.map_id, "park");
        assert_eq!(host.ui.runtime.terrain.load_serial, 1);
        assert!(host.catalogs["manifest"]["resources"]["derived/proepi/aopen01.webm"].is_object());
    }
    ui(&mut app, UiAction::StartGame);
    {
        let host = app.world().resource::<GameHost>();
        assert_eq!(host.snapshot["mapId"], original["mapId"]);
        assert_eq!(
            host.snapshot["mapDecorations"]["loadSerial"],
            original["mapDecorations"]["loadSerial"]
        );
        assert_eq!(host.snapshot["player"]["name"], "第二人生");
        assert_eq!(
            host.ui
                .runtime
                .sequence
                .as_ref()
                .unwrap()
                .cues
                .front()
                .unwrap()
                .kind,
            "prologue"
        );
        assert!(
            host.ui.runtime.terrain.slots.iter().all(Option::is_none),
            "NewGame resets retained surfaces before the queued prologue is displayed"
        );
        assert!(host.ui.runtime.terrain.map_id.is_empty());
        assert!(host.ui.runtime.map.map_id.is_empty());
        assert_eq!(host.ui.runtime.map.clock, 0);
    }
    // Escape is the public movie skip action. The first new map frame must
    // reconstruct only the original four initial surfaces, despite key reuse.
    ui(&mut app, UiAction::AdvancePresentation);
    let host = app.world().resource::<GameHost>();
    assert_eq!(host.ui.screen, Screen::Game);
    assert_oracle_slots(&host.ui.runtime.terrain, "park", "declared-start", 2);
    assert!(
        !host
            .ui
            .runtime
            .terrain
            .slots
            .iter()
            .flatten()
            .any(|slot| slot.column == 0)
    );
}
