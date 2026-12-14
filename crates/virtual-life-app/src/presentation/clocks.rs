use super::*;

#[cfg(test)]
#[path = "bonus_audio_tests.rs"]
mod bonus_audio_tests;

#[cfg(test)]
#[path = "battle_audio_calls_tests.rs"]
mod battle_audio_calls_tests;

#[cfg(test)]
#[path = "firebee_audio_tests.rs"]
mod firebee_audio_tests;

#[cfg(test)]
#[path = "firebee_audio_exit_tests.rs"]
mod firebee_audio_exit_tests;

pub(crate) fn update_options_back(ui: &mut PresentationState, elapsed_ms: u32) {
    let page = s(&ui.profile, "/_optionsPage");
    let key = format!("{:?}:{page}", ui.screen);
    let mut elapsed = u64::from(elapsed_ms);
    let in_game_exit = ui.screen == Screen::ExitConfirm && ui.profile["_exitApplication"] != true;
    if ui.runtime.last_key != key {
        let system_menu = |key: &str| matches!(key, "Options:menu" | "Options:");
        let child = ui.screen == Screen::Saves
            || in_game_exit
            || ui.screen == Screen::Options && matches!(page, "volume" | "exit");
        if child && system_menu(&ui.runtime.last_key) {
            ui.runtime.suspended_system_back = Some(SuspendedSystemBack {
                elapsed: ui.runtime.options_elapsed,
                frames: ui.runtime.options_frames,
                first: ui.runtime.options_first,
                suspended_at: ui.time_ms.saturating_sub(elapsed),
            });
        } else if !child && !system_menu(&key) {
            ui.runtime.suspended_system_back = None;
        }
        let resumed = if system_menu(&key) {
            ui.runtime.suspended_system_back.take()
        } else {
            None
        };
        ui.runtime.last_key = key;
        if let Some(clock) = resumed {
            ui.runtime.options_elapsed = clock.elapsed;
            ui.runtime.options_frames = clock.frames;
            ui.runtime.options_first = clock.first;
            elapsed = ui.time_ms.saturating_sub(clock.suspended_at);
        } else {
            ui.runtime.options_elapsed = 0;
            ui.runtime.options_frames = [0, 0];
            ui.runtime.options_first = true;
        }
    }

    if !in_game_exit
        && !matches!(
            ui.screen,
            Screen::Options | Screen::Saves | Screen::MainOptions
        )
    {
        return;
    }
    if ui.runtime.options_first {
        // The first visible call decodes frame zero and starts this panel's clock.
        ui.runtime.options_first = false;
        ui.runtime.options_elapsed = 0;
        return;
    }
    ui.runtime.options_elapsed += elapsed;
    if ui.screen == Screen::Saves && ui.saves.confirm {
        // Pause the decorative Back animation behind the modal.
        return;
    }
    if ui.runtime.options_elapsed > 114 {
        ui.runtime.options_elapsed = 0;
        ui.runtime.options_frames = [
            (ui.runtime.options_frames[0] + 1) % 6,
            (ui.runtime.options_frames[1] + 1) % 5,
        ];
    }
}

/// Called exactly once per visible, unpaused application frame, before composition.
/// Frame-based original animations advance once per visible iteration.
pub fn update_presentation(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    if ui.screen == Screen::Game
        && !super::sequence_active(ui)
        && let Some(camera) = ui.runtime.travel_return_camera.take()
    {
        ui.camera = camera;
        ui.profile["_cameraManual"] = json!(true);
    }
    super::preload::update(c, snapshot, ui);
    update_options_back(ui, elapsed_ms);
    if ui.screen == Screen::MapOverview && !ui.runtime.overview_first {
        ui.runtime.overview_elapsed += u64::from(elapsed_ms);
        if ui.runtime.overview_elapsed > 100 {
            ui.runtime.overview_elapsed = 0;
            ui.runtime.overview_frame += 1;
        }
    }
    if ui.screen == Screen::Game && ["dialogue", "choice"].contains(&s(snapshot, "/pending/kind")) {
        super::events::advance_scene(&snapshot["scene"], ui, elapsed_ms);
    } else {
        ui.runtime.pattern = PatternAnimationState {
            direction: ui.runtime.pattern.direction,
            ..Default::default()
        };
    }
    let round = n(snapshot, "/pending/state/round");
    if s(snapshot, "/pending/game") == "tracking" && ui.runtime.tracking_round != round {
        ui.runtime.tracking_round = round;
        ui.runtime.tracking_transformed = false;
        super::native_tracking::reset_transform(ui);
    }
    super::minigames::prepare_spirit_slot_palette(c, snapshot, ui);
    // 0041ea10 keeps drawing the map while its spirit description waits for
    // input. The competition renders its map on the ready submission boundary.
    let map_snapshot = snapshot["pending"]["spirit"].as_i64().map(|_| {
        let mut snapshot = snapshot.clone();
        snapshot["pending"] = Value::Null;
        snapshot["_skipAttachedSpirit"] = json!(true);
        snapshot
    });
    if super::native_result(snapshot, ui) && super::events::blocking(ui) {
        // Native result panels delay queued map effects. Uptime advances,
        // but the settled next map must not destroy the visible map's state.
        ui.runtime.map.clock = ui.runtime.map.clock.saturating_add(u64::from(elapsed_ms));
    } else {
        update_map(c, map_snapshot.as_ref().unwrap_or(snapshot), ui, elapsed_ms);
    }
    super::competition::update(snapshot, ui);
    update_animations(c, snapshot, ui, elapsed_ms);
    update_sounds(c, snapshot, ui, elapsed_ms);
    if !crate::scene::same_json_representation(&ui.runtime.previous_snapshot, snapshot) {
        ui.runtime.previous_snapshot = snapshot.clone();
    }
}

#[cfg(test)]
mod map_snapshot_tests {
    use super::*;

    #[test]
    fn overview_marker_waits_for_first_draw_and_reads_legacy_border_fields() {
        let c = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let mut ui = PresentationState {
            screen: Screen::MapOverview,
            ..Default::default()
        };
        crate::presentation::reset_overview_clock(&mut ui);
        for (elapsed, frame) in [(5000, 0), (0, 0), (100, 0), (1, 1), (0, 1), (5000, 2)] {
            update_presentation(&c, &Value::Null, &mut ui, elapsed);
            assert_eq!(ui.runtime.overview_frame, frame);
            crate::presentation::finish_overview_submission(&mut ui);
            let mut restored: PresentationState = serde_json::from_value(json!(&ui)).unwrap();
            update_presentation(&c, &Value::Null, &mut restored, 1);
            let mut uninterrupted = ui.clone();
            update_presentation(&c, &Value::Null, &mut uninterrupted, 1);
            assert_eq!(
                json!(restored),
                json!(uninterrupted),
                "the marker clock survives a presentation round trip"
            );
        }
        ui.screen = Screen::Game;
        update_presentation(&c, &Value::Null, &mut ui, 1);
        ui.screen = Screen::MapOverview;
        crate::presentation::reset_overview_clock(&mut ui);
        update_presentation(&c, &Value::Null, &mut ui, 1000);
        assert_eq!(ui.runtime.overview_frame, 0);
        let mut legacy = json!(&ui);
        legacy["runtime"]
            .as_object_mut()
            .unwrap()
            .remove("overview_first");
        legacy["runtime"]["overview_color"] = json!(4);
        legacy["runtime"]["overview_pending_color"] = json!(0);
        assert!(serde_json::from_value::<PresentationState>(legacy).is_ok());
    }

    #[test]
    fn native_options_back_decodes_zero_on_first_visible_call_then_waits_one_interval() {
        let c = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        for screen in [Screen::Options, Screen::Saves, Screen::MainOptions] {
            let mut ui = PresentationState {
                screen,
                ..Default::default()
            };
            update_presentation(&c, &Value::Null, &mut ui, 500);
            assert_eq!(ui.runtime.options_frames, [0, 0]);
            assert!(!ui.runtime.options_first);
            update_presentation(&c, &Value::Null, &mut ui, 114);
            assert_eq!(ui.runtime.options_frames, [0, 0]);
            update_presentation(&c, &Value::Null, &mut ui, 1);
            assert_eq!(ui.runtime.options_frames, [1, 1]);
            update_presentation(&c, &Value::Null, &mut ui, 500);
            assert_eq!(
                ui.runtime.options_frames,
                [2, 2],
                "a delayed frame still advances only once"
            );
        }
    }

    #[test]
    fn previous_snapshot_preserves_nested_signed_zero_without_a_sequence_change() {
        let c = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let mut ui = PresentationState::default();
        let mut snapshot = json!({
            "lastSeq":7,"revision":3,
            "pending":{"state":{"values":[{"value":0.0}]}}
        });
        update_presentation(&c, &snapshot, &mut ui, 16);
        snapshot["pending"]["state"]["values"][0]["value"] = json!(-0.0);
        assert_eq!(ui.runtime.previous_snapshot, snapshot);
        assert_ne!(
            ui.runtime.previous_snapshot.to_string(),
            snapshot.to_string()
        );
        update_presentation(&c, &snapshot, &mut ui, 16);
        assert_eq!(
            serde_json::to_vec(&ui.runtime.previous_snapshot).unwrap(),
            serde_json::to_vec(&snapshot).unwrap()
        );
        assert_eq!(ui.runtime.previous_snapshot["lastSeq"], 7);
        assert_eq!(ui.runtime.previous_snapshot["revision"], 3);
    }

    #[test]
    fn map_animation_continues_during_dice_and_uses_the_walk_viewport() {
        use super::super::update_presentation;
        let manifest = json!({"resources":{"cd/data/map/test/art.flc":{"sha256":"a"}},"objects":[{"sha256":"a","media":{"frames":5,"width":20,"height":20,"speedRaw":100}}]});
        let maps = json!({"maps":[{"id":"test","sourceResource":"cd/data/map/test/test.mmi","chips":[{"row":0,"column":0}],"chipOrigin":{"x":320,"y":245},"chipSize":{"width":0,"height":0},"legacySections":{"Spirit_0":{"File":"art.flc","Pos":{"signed":[10,10]},"Speed":{"signed":[10]},"Repeat":{"signed":[1]}}}}]});
        let c = SceneContent {
            manifest: &manifest,
            maps: &maps,
            rules: &Value::Null,
        };
        let snapshot = json!({"mapId":"test","tileId":0,"phase":"playing","pending":null,"mapDecorations":{"loadSerial":1,"delaysMs":[5000]},
            "spirits":{"active":0,"positions":[{"row":0,"column":0}]}});
        let original = snapshot.clone();
        let cannon_frame = |ui: &PresentationState| {
            let mut frame = crate::scene::SceneFrame::default();
            super::super::map::compose(&mut frame, &c, &snapshot, ui);
            frame
                .sprites
                .iter()
                .find(|sprite| sprite.id == "dice-cannon")
                .map(|sprite| sprite.frame)
        };
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        update_presentation(&c, &snapshot, &mut ui, 16);
        update_presentation(&c, &snapshot, &mut ui, 101);
        assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 1);
        assert_eq!(ui.runtime.map.spirit_frame(0, 0), 1);
        assert_eq!(cannon_frame(&ui), Some(0));
        ui.runtime.map.cannon_frame = 6;
        ui.runtime.map.cannon_animating = true;

        ui.runtime.motion = Some(MotionSequence {
            snapshot: snapshot.clone(),
            frames: vec![
                MotionPose {
                    die: Some(("install/ani/pm06a17.flc".into(), 0)),
                    ..Default::default()
                },
                MotionPose {
                    actor_position: Some((2000, 2000)),
                    walking: true,
                    ..Default::default()
                },
                MotionPose {
                    actor_position: Some((320, 245)),
                    walking: true,
                    ..Default::default()
                },
            ],
            next_pending: true,
            ..Default::default()
        });
        update_presentation(&c, &snapshot, &mut ui, 101);
        assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 2);
        assert_eq!(ui.runtime.map.spirit_frame(0, 0), 2);
        assert_eq!(cannon_frame(&ui), None);
        update_presentation(&c, &snapshot, &mut ui, 101);
        assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 2);
        assert_eq!(ui.runtime.map.spirit_frame(0, 0), 3);
        assert_eq!(cannon_frame(&ui), Some(6));
        update_presentation(&c, &snapshot, &mut ui, 101);
        assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 3);
        assert_eq!(ui.runtime.map.spirit_frame(0, 0), 4);
        assert_eq!(super::super::motion(&ui).unwrap().snapshot, original);
        update_presentation(&c, &snapshot, &mut ui, 101);
        assert!(!super::super::motion_active(&ui));
        assert_eq!(cannon_frame(&ui), Some(0));
        assert_eq!(ui.runtime.map.decorations[0].displayed_frame, 4);
        assert_eq!(ui.runtime.map.spirit_frame(0, 0), 5);
        assert_eq!(snapshot, original);
        assert_eq!(ui.runtime.previous_snapshot, original);
    }
}

/// Preserve the original per-display-frame dice, ten-frame turns and
/// twenty-four integer movement increments before revealing the next scene.
pub fn accept_response(
    c: &SceneContent<'_>,
    previous: &Value,
    next: &Value,
    events: &[Value],
    ui: &mut PresentationState,
) {
    super::native_tracking::capture(c, previous, next, ui);
    super::native_panels::accept_equipment_result(previous, next, events, ui);
    super::native_panels::accept_stat_shop_purchase(previous, next, ui);
    super::native_panels::accept_furniture_growth(previous, next, ui);
    // 0040B49F and 0040B725 construct and seek a fresh FLC for each
    // dialogue or choice, including consecutive nodes using the same file.
    if super::native_event_dialogue(next) && events.iter().any(|event| event["type"] == "dialogue")
    {
        ui.runtime.animations.remove("event-next");
    }
    if super::map::n1_choice_options(next).is_some()
        && events.iter().any(|event| event["type"] == "choice")
    {
        ui.runtime.animations.remove("event-selector");
        ui.runtime.n1_choice_arrow_row = None;
    }
    if events.iter().any(|event| {
        ["newGameStarted", "reincarnated"].contains(&s(event, "/type"))
            || s(event, "/type") == "spiritEncounterFinished" && n(event, "/spiritId") != 0
    }) {
        ui.runtime.spirit_audio = None;
    }
    if let Some(answer) = events
        .iter()
        .find(|event| s(event, "/type") == "examAnswer")
    {
        ui.profile["_schoolAnswerEvent"] = json!({"revision":next["revision"],"answer":answer,"previousView":previous["nativeView"]});
    }
    if events
        .iter()
        .any(|event| ["newGameStarted", "reincarnated"].contains(&s(event, "/type")))
    {
        ui.runtime.motion = None;
        ui.runtime.terrain = MapTerrainState::default();
        ui.runtime.map = MapAnimationState::default();
        ui.allocations = json!({"intelligence":0,"morality":0,"charm":0,"stamina":0});
        for key in [
            "_allocation",
            "_nativeSchool",
            "_schoolAnswerEvent",
            "_nativePanel",
            "_nativeFortune",
            "_nativeCuePhase",
            "_schoolAudioPhase",
            "_schoolAudioSelection",
            "_housingAudioPhase",
        ] {
            ui.profile[key] = Value::Null;
        }
    }
    if previous["mapId"] != next["mapId"]
        || events.iter().any(|event| {
            ["newGameStarted", "reincarnated", "stageChanged"].contains(&s(event, "/type"))
        })
    {
        // A stage reset can reload the same map at a different starting tile.
        let camera_event = events
            .iter()
            .rev()
            .find(|event| ["stageChanged", "travelEnded"].contains(&s(event, "/type")));
        let camera = camera_event
            .and_then(|event| serde_json::from_value::<(i32, i32)>(event["camera"].clone()).ok());
        let returned = camera_event.is_some_and(|event| event["type"] == "travelEnded");
        // Keep the destination camera off the queued frames of the journey home.
        ui.runtime.travel_return_camera = camera.filter(|_| returned);
        let stage_camera = camera.filter(|_| !returned);
        ui.camera = stage_camera.unwrap_or_default();
        ui.profile["_cameraManual"] = json!(stage_camera.is_some());
    }
    super::events::accept(c, previous, next, events, ui);
    let retained_firebee_exit = events
        .iter()
        .any(|event| s(event, "/type") == "firebeeGameplayFrame" && b(event, "/completed"))
        && ui.runtime.sequence.as_ref().is_some_and(|sequence| {
            sequence.cues.iter().any(|cue| {
                cue.kind == "firebee-gameplay-frame"
                    && b(&cue.data, "/completed")
                    && super::minigames::valid_firebee_frame(cue)
            })
        })
        || ui.runtime.sequence.as_ref().is_some_and(|sequence| {
            sequence.cues.iter().any(|cue| {
                cue.kind == "minigame-reward-frame"
                    && s(&cue.data, "/snapshot/pending/game") == "firebee"
                    && super::minigames::valid_reward_frame(cue)
            })
        });
    if !retained_firebee_exit
        && events
            .iter()
            .any(|event| s(event, "/type") == "minigameCompleted" && s(event, "/game") == "firebee")
    {
        // Compatibility responses without a retained submission release here.
        // Current gameplay and reward exits release only after their last Flip.
        ui.runtime
            .one_shots
            .retain(|sound| !sound.id.starts_with("firebee-"));
    }
}

/// One original movement segment, in the same queue as the effects at its end.
/// A passing payday must finish before the next segment starts (004159a0).
pub(super) fn motion_cue(
    c: &SceneContent<'_>,
    snapshot: &Value,
    effect: &Value,
    next_pending: bool,
    first_entry_step: bool,
) -> Option<NativeCue> {
    if snapshot["player"].is_null() {
        return None;
    }
    let Some(map) = a(c.maps, "/maps")
        .iter()
        .find(|v| v["id"] == snapshot["mapId"])
    else {
        return None;
    };
    let mut sequence = MotionSequence {
        snapshot: snapshot.clone(),
        next_pending,
        ..Default::default()
    };
    sequence.snapshot["pending"] = Value::Null;
    sequence.snapshot["scene"] = Value::Null;
    let mut facing = effect["fromFacing"]
        .as_i64()
        .unwrap_or(i64::from(n(snapshot, "/mapFacing")))
        .clamp(0, 3) as u8;
    if s(effect, "/type") == "diceRolled" {
        let rolled = n(effect, "/rolled");
        if (1..=8).contains(&rolled) {
            let resource = format!("install/ani/pm06a{}.flc", rolled + 14);
            let count = n(&c.media(&resource), "/frameCount").max(1) as u32;
            for frame in 0..count {
                sequence.frames.push(MotionPose {
                    die: Some((resource.clone(), frame)),
                    facing,
                    ..Default::default()
                });
            }
        }
    }
    let character = (if s(snapshot, "/player/sex") == "female" {
        31
    } else {
        0
    }) + n(snapshot, "/life/stage")
        + n(snapshot, "/life/profession").max(0);
    let directory = c.rules["characters"]["directories"][character.max(0) as usize]
        .as_str()
        .unwrap_or("");
    let model = directory
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("m00");
    let resource = |direction: usize| {
        let suffix = c.rules["characters"]["animationSuffixes"][direction]
            .as_str()
            .unwrap_or("");
        c.resolve(&format!(
            "{directory}{}",
            suffix.replacen("M00", model, 1).replacen("m00", model, 1)
        ))
    };
    let directions = [(-1, 1), (-1, -1), (1, -1), (1, 1)];
    let turns: [[Option<usize>; 4]; 4] = [
        [Some(0), Some(8), None, Some(4)],
        [Some(5), Some(1), Some(9), None],
        [None, Some(6), Some(2), Some(10)],
        [Some(11), None, Some(7), Some(3)],
    ];
    if s(effect, "/type") == "moved" {
        let movement = effect;
        let mut previous_tile = n(movement, "/fromTileId").max(0) as usize;
        sequence.snapshot["tileId"] = json!(previous_tile);
        sequence.snapshot["mapFacing"] = json!(facing);
        let mut position = super::map::world(map, previous_tile);
        for (step, tile) in a(movement, "/tiles").iter().enumerate() {
            let tile = tile.as_u64().unwrap_or(0) as usize;
            let from = &map["chips"][previous_tile];
            let to = &map["chips"][tile];
            let delta = (
                n(to, "/column") - n(from, "/column"),
                n(to, "/row") - n(from, "/row"),
            );
            let Some(direction) = directions.iter().position(|value| *value == delta) else {
                continue;
            };
            // 004150A0 gives the entry step a straight-walk action number.
            if !(first_entry_step && step == 0)
                && let Some(turn) = turns[direction][facing as usize]
                && turn > 3
            {
                let actor_resource = resource(turn);
                let count = n(&c.media(&actor_resource), "/frameCount").max(1) as u32;
                for frame in 0..10 {
                    sequence.frames.push(MotionPose {
                        actor_resource: Some(actor_resource.clone()),
                        actor_position: Some(position),
                        actor_frame: frame % count,
                        facing: direction as u8,
                        ..Default::default()
                    });
                }
            }
            facing = direction as u8;
            let actor_resource = resource(direction);
            let count = n(&c.media(&actor_resource), "/frameCount").max(1) as u32;
            let origin = position;
            for frame in 0..24 {
                position = (
                    origin.0 + delta.0.signum() * (n(map, "/chipSize/width") * (frame + 1) / 48),
                    origin.1 + delta.1.signum() * (n(map, "/chipSize/height") * (frame + 1) / 48),
                );
                sequence.frames.push(MotionPose {
                    actor_resource: Some(actor_resource.clone()),
                    actor_position: Some(position),
                    actor_frame: frame as u32 % count,
                    facing,
                    walking: true,
                    ..Default::default()
                });
            }
            previous_tile = tile;
        }
    }
    (!sequence.frames.is_empty()).then_some(NativeCue {
        kind: "motion".into(),
        motion: Some(sequence),
        data: if s(effect, "/type") == "diceRolled" {
            json!({"terrainRoute":effect})
        } else {
            Value::Null
        },
        ..Default::default()
    })
}

fn field(v: &Value, name: &str, index: usize) -> i32 {
    v[name]["signed"][index]
        .as_i64()
        .or_else(|| v[name]["bytes"][index].as_i64())
        .unwrap_or(0) as i32
}
pub(super) fn initialize_map(c: &SceneContent<'_>, snapshot: &Value, ui: &mut PresentationState) {
    let Some(map) = a(c.maps, "/maps")
        .iter()
        .find(|v| v["id"] == snapshot["mapId"])
    else {
        return;
    };
    let state = &mut ui.runtime.map;
    let map_id = s(map, "/id");
    let load_serial = snapshot["mapDecorations"]["loadSerial"]
        .as_i64()
        .unwrap_or(-1);
    if state.map_id != map_id || state.load_serial != load_serial {
        *state = MapAnimationState {
            map_id: map_id.into(),
            load_serial,
            spirit_animations: Some(Default::default()),
            ..Default::default()
        };
        let directory = s(map, "/sourceResource")
            .rsplit_once('/')
            .map(|(v, _)| v)
            .unwrap_or("");
        if let Some(sections) = map["legacySections"].as_object() {
            for (name, v) in sections {
                if name.starts_with("Spirit_") || name.starts_with("Floater_") {
                    let foreground = name.starts_with("Floater_");
                    let resource = c.resolve(&format!("{directory}/{}", s(v, "/File")));
                    let meta = c.media(&resource);
                    let index = name
                        .rsplit_once('_')
                        .and_then(|(_, v)| v.parse::<usize>().ok())
                        .unwrap_or(0);
                    state.decorations.push(MapDecoration {
                        id: format!("map-decoration-{name}"),
                        resource,
                        position: (field(v, "Pos", 0), field(v, "Pos", 1)),
                        dimensions: (n(&meta, "/width"), n(&meta, "/height")),
                        foreground,
                        frames: n(&meta, "/frameCount").max(1) as u32,
                        interval: if foreground {
                            u64::MAX
                        } else {
                            1000 / field(v, "Speed", 0).max(1) as u64
                        },
                        repeat: field(v, "Repeat", 0) == 1,
                        delay: snapshot["mapDecorations"]["delaysMs"][index]
                            .as_u64()
                            .unwrap_or(u64::MAX),
                        initial: true,
                        playing: true,
                        ..Default::default()
                    });
                } else if name.starts_with("PalCycling_") {
                    let first = field(v, "FirstColor", 0).clamp(0, 255) as u8;
                    let last = field(v, "LastColor", 0).clamp(0, 255) as u8;
                    state.cycles.push(PaletteCycle {
                        first,
                        last,
                        kind: field(v, "Type", 0) as u8,
                        interval: 1000 / field(v, "Speed", 0).max(1) as u64,
                        position: first,
                        direction: 1,
                        mapping: (0..=255).collect(),
                        ..Default::default()
                    });
                }
            }
        }
        MapAnimationState::order_decorations(&mut state.decorations);
    }
}

pub(super) fn update_map(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    dt: u32,
) {
    update_map_frame(c, snapshot, ui, dt, false);
}

pub(super) fn redraw_arrival_map(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
) {
    update_map_frame(c, snapshot, ui, 0, true);
}

fn update_map_frame(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    dt: u32,
    arrival_redraw: bool,
) {
    initialize_map(c, snapshot, ui);
    let Some(map) = a(c.maps, "/maps")
        .iter()
        .find(|map| map["id"] == snapshot["mapId"])
    else {
        return;
    };
    let motion = super::motion(ui);
    let lottery = s(snapshot, "/pending/game") == "spiritSlots";
    // 00410030 still redraws the map on the final slowdown iteration.
    // The following Sleep(1000) keeps the submitted map and slot indices.
    let lottery_redraw = lottery
        && (s(snapshot, "/pending/state/phase") != "result"
            || s(&ui.runtime.previous_snapshot, "/pending/game") == "spiritSlots"
                && s(&ui.runtime.previous_snapshot, "/pending/state/phase") == "stopping");
    let poll_cannon = ui.screen == Screen::Game && motion.is_none() && !lottery;
    let map_active = matches!(ui.screen, Screen::Game | Screen::Help)
        && (arrival_redraw || lottery_redraw || snapshot["pending"].is_null());
    let viewport = map_active.then(|| {
        let actor = super::map::actor_position(map, snapshot);
        super::map::camera_for_snapshot(ui, snapshot, actor)
    });
    if map_active {
        super::sample_map_fps(&mut ui.profile);
    }
    let state = &mut ui.runtime.map;
    // Old web captures did not store this baseline. Their saved elapsed fields
    // already account for the preceding map clock; only new time may advance.
    state.last_draw_clock.get_or_insert(state.clock);
    state.clock = state.clock.saturating_add(u64::from(dt));
    let Some((cx, cy)) = viewport else {
        return;
    };
    let previous_draw = state.last_draw_clock.unwrap_or(0);
    let draw_dt = state.clock.saturating_sub(previous_draw);
    state.last_draw_clock = Some(state.clock);
    let clock = state.clock;
    for item in &mut state.decorations {
        if item.foreground {
            continue;
        }
        let (x, y) = (item.position.0 - cx, item.position.1 - cy);
        if x <= -item.dimensions.0 || y <= -item.dimensions.1 || x >= 640 || y >= 480 {
            continue;
        }
        let elapsed = item
            .last_tick
            .map(|last| clock.saturating_sub(last))
            .unwrap_or(u64::MAX);
        if item.repeat {
            if elapsed > item.interval {
                item.last_tick = Some(clock);
                if item.initial {
                    item.initial = false
                } else {
                    item.frame = (item.frame + 1) % item.frames;
                    item.displayed_frame = item.frame;
                }
            }
        } else if item.playing {
            if elapsed > item.interval {
                item.last_tick = Some(clock);
                if item.frame + 1 == item.frames {
                    item.playing = false;
                    item.frame = 0;
                } else {
                    item.frame += 1;
                    item.displayed_frame = item.frame;
                }
            }
        } else if elapsed > item.delay {
            item.last_tick = Some(clock);
            item.playing = true;
        }
    }
    for cycle in &mut state.cycles {
        if cycle.due(clock) {
            cycle.last_tick = Some(clock);
            if cycle.first >= cycle.last {
                continue;
            }
            if cycle.kind == 0 {
                cycle.mapping[cycle.first as usize..=cycle.last as usize].rotate_right(1);
            } else if cycle.kind == 1 {
                cycle.position = (i16::from(cycle.position) + i16::from(cycle.direction)) as u8;
                if cycle.position == cycle.last || cycle.position == cycle.first {
                    cycle.direction *= -1;
                } else {
                    cycle.mapping[cycle.position as usize] = if cycle.direction == 1 {
                        cycle.first
                    } else {
                        cycle.position
                    };
                }
            }
        }
    }
    update_map_spirits(snapshot, state, previous_draw);
    // The help background and walking draw the decoded cannon without polling
    // it. An ordinary map iteration measures elapsed time since the prior poll.
    if arrival_redraw {
        return;
    }
    state.cannon_elapsed += draw_dt;
    if !poll_cannon {
        return;
    }
    let interval = if state.cannon_animating { 100 } else { 5000 };
    if state.cannon_elapsed > interval {
        state.cannon_elapsed = 0;
        if !state.cannon_animating {
            state.cannon_animating = true;
        } else {
            let frames = n(&c.media("install/ani/pm06a14.flc"), "/frameCount").max(1) as u32;
            state.cannon_frame = state.cannon_frame.saturating_add(1);
            if state.cannon_frame >= frames {
                state.cannon_frame = 0;
                state.cannon_animating = false;
            }
        }
    }
}

fn update_map_spirits(snapshot: &Value, state: &mut MapAnimationState, previous_draw: u64) {
    let count = a(snapshot, "/spirits/positions").len().min(5);
    if count == 0 || !super::map::spirits_on_map(snapshot) {
        return;
    }
    let legacy = state
        .spirit_animations
        .is_none()
        .then(|| MapSpiritAnimation {
            frame: std::mem::take(&mut state.spirit_frame),
            last_tick: Some(
                previous_draw.saturating_sub(std::mem::take(&mut state.spirit_elapsed)),
            ),
        });
    let animations = state.spirit_animations.get_or_insert_with(Default::default);
    let attached = snapshot["spirits"]["active"].as_u64();
    let facing = n(snapshot, "/mapFacing").clamp(0, 3) as usize;
    let skip_attached = b(snapshot, "/_skipAttachedSpirit");
    for (index, directions) in animations.iter_mut().take(count).enumerate() {
        let follows = attached == Some(index as u64);
        let animation = &mut directions[if follows { facing } else { 0 }];
        if let Some(previous) = legacy {
            *animation = previous;
        }
        if follows && skip_attached {
            continue;
        }
        // 004585C0 consumes the first eligible draw at frame zero and never
        // catches up multiple frames after an orientation or screen change.
        match animation.last_tick {
            None => animation.last_tick = Some(state.clock),
            Some(last) if state.clock.saturating_sub(last) > 100 => {
                animation.last_tick = Some(state.clock);
                animation.frame = animation.frame.wrapping_add(1);
            }
            _ => {}
        }
    }
}

fn advance_cues(
    c: &SceneContent<'_>,
    sounds: &mut Vec<SceneSound>,
    elapsed_ms: u32,
    device_audio: bool,
) {
    // Sink creation, browser suspension and loading can all lag the game
    // clock. Device feedback alone advances/exhausts these native buffers.
    if device_audio {
        return;
    }
    sounds.retain_mut(|sound| {
        if sound.paused {
            return true;
        }
        let Some(duration) = c.manifest["_audioDurations"]
            .get(&sound.resource_id)
            .and_then(Value::as_u64)
        else {
            return true;
        };
        let position = sound
            .position_ms
            .unwrap_or(0)
            .saturating_add(u64::from(elapsed_ms));
        sound.position_ms = Some(position);
        position < duration
    });
}
pub(super) fn advance_one_shots(c: &SceneContent<'_>, ui: &mut PresentationState, dt: u32) {
    advance_cues(c, &mut ui.runtime.one_shots, dt, ui.runtime.device_audio);
}
/// A submitted battle/minigame draw can outlive its domain activity. Consume its
/// Play/Stop calls once; the sequence has already advanced sound positions.
pub(super) fn accept_submitted_frame(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
) {
    update_sounds(c, snapshot, ui, 0);
    ui.runtime.previous_snapshot = snapshot.clone();
}
pub(super) fn queue_sound(ui: &mut PresentationState, id: &str, resource: &str, serial: u64) {
    ui.runtime.one_shots.retain(|sound| sound.id != id);
    ui.runtime.one_shots.push(SceneSound {
        id: id.into(),
        resource_id: resource.into(),
        restart_serial: serial,
        position_ms: Some(0),
        ..Default::default()
    });
}

fn profile_hover_play(
    ui: &mut PresentationState,
    released: Option<&str>,
    button: impl Fn(&str) -> bool,
) -> bool {
    // The loop tests every hover flag before locking the newly selected sex.
    // Press, release and the locked branch all leave the saved flags intact.
    let locked = match released {
        Some("profile-female") => "profile-male",
        Some("profile-male") => "profile-female",
        _ if s(&ui.profile, "/sex") == "female" => "profile-female",
        _ => "profile-male",
    };
    let fields = &ui.runtime.profile_field_buttons;
    let field_release = released.is_some_and(|id| fields.iter().any(|field| field == id));
    let pressed = |id: &str| {
        Some(id) == released.or(ui.pressed.as_deref())
            || field_release && fields.iter().any(|field| field == id)
    };
    let hovered = ui.hover.as_deref().filter(|id| button(id));
    let flags = &mut ui.runtime.profile_hover_audio;
    flags.retain(|id, _| id == locked || pressed(id) || Some(id.as_str()) == hovered);
    if let Some(id) = hovered.filter(|id| *id != locked && !pressed(id)) {
        flags.insert(id.into(), !flags.contains_key(id));
    }
    flags.values().any(|entered| *entered)
}

fn ui_sounds(c: &SceneContent<'_>, ui: &mut PresentationState, elapsed_ms: u32) -> Vec<SceneSound> {
    let (old_ui, game): (Vec<_>, Vec<_>) = std::mem::take(&mut ui.runtime.one_shots)
        .into_iter()
        .partition(|sound| sound.id.starts_with("ui-"));
    ui.runtime.one_shots = game;
    let mut sounds = old_ui;
    advance_cues(c, &mut sounds, elapsed_ms, ui.runtime.device_audio);
    let meta = c.native_profile();
    let button = |id: &str| {
        a(meta, "/buttons")
            .iter()
            .any(|v| id == format!("profile-{}", s(v, "/id")))
    };
    let menu_button = |id: &str| ["menu-0", "menu-1", "menu-2", "menu-3"].contains(&id);
    let menu_play = if ui.screen == Screen::Menu {
        // A pressed or released button draws its third cel without writing
        // either hover flag. The other buttons still update normally.
        if let Some(pressed) = ui.pressed.as_deref().filter(|id| menu_button(id)) {
            ui.runtime
                .main_menu_hover_audio
                .take_if(|hover| hover.button != pressed);
        } else {
            ui.runtime.main_menu_hover_audio = ui
                .hover
                .as_deref()
                .filter(|id| menu_button(id))
                .map(|button| MainMenuHoverAudio {
                    button: button.into(),
                    entered: ui
                        .runtime
                        .main_menu_hover_audio
                        .as_ref()
                        .is_none_or(|hover| hover.button != button),
                });
        }
        ui.runtime
            .main_menu_hover_audio
            .as_ref()
            .is_some_and(|hover| hover.entered)
    } else {
        false
    };
    let serial = ui.profile["_uiClickSerial"].as_u64().unwrap_or(0);
    let seen = ui.profile["_uiSoundClickSerial"].as_u64().unwrap_or(0);
    let clicked = s(&ui.profile, "/_uiClickControl").to_owned();
    let source_screen = ui
        .profile
        .get("_uiClickScreen")
        .and_then(|value| serde_json::from_value::<Screen>(value.clone()).ok())
        .unwrap_or(ui.screen);
    let released = (serial != seen && source_screen == Screen::Profile && button(&clicked))
        .then_some(clicked.as_str());
    // Opening the name editor still belongs to the last creator poll. Its
    // modal wait performs no subsequent button polls.
    let profile_play = ui.screen == Screen::Profile
        && (!b(&ui.profile, "/_nameDialog") || released == Some("profile-name"))
        && profile_hover_play(ui, released, button);
    let clicked = clicked.as_str();
    let hover_play =
        (menu_play || profile_play) && !sounds.iter().any(|sound| sound.id == "ui-profile-hover");
    let main_load = ui.profile["_uiClickMainLoad"]
        .as_bool()
        .unwrap_or(ui.saves.parent_return == Screen::Menu);
    // 0x420db0 owns btnmove/btndown. The native menu/profile use both;
    // main-menu load uses btnmove only on selection, options only on Back.
    // In-game panels and the shared 0x4251e0 confirmation have no UI cue.
    let click_sound = if button(clicked)
        || ["profile-confirm", "profile-cancel"].contains(&clicked)
        || menu_button(clicked)
        || source_screen == Screen::MainOptions && clicked == "main-options-back"
        || source_screen == Screen::Saves
            && main_load
            && ["load-selected", "save-back"].contains(&clicked)
    {
        Some(("ui-profile-click", "clickSound"))
    } else if source_screen == Screen::Saves
        && main_load
        && (clicked.starts_with("save-slot-") || ["save-previous", "save-next"].contains(&clicked))
    {
        Some(("ui-profile-hover", "hoverSound"))
    } else {
        None
    };
    let click_sound = click_sound.filter(|(id, _)| {
        // Multiple creator hits use the same DirectSound buffer at its current
        // cursor, so one Bevy track covers all the requests in this poll.
        serial != seen
            && (source_screen != Screen::Profile || !sounds.iter().any(|sound| sound.id == *id))
    });
    let mut add = |id: &str, resource: &str| {
        if resource.is_empty() {
            return;
        }
        sounds.retain(|sound| sound.id != id);
        sounds.push(SceneSound {
            id: id.into(),
            resource_id: c.resolve(resource),
            restart_serial: ui.runtime.frame_number,
            position_ms: Some(0),
            ..Default::default()
        });
    };
    // Stop followed by Play leaves an unfinished secondary
    // buffer at its cursor. Play can start a new tail after natural end.
    if hover_play {
        add("ui-profile-hover", s(meta, "/hoverSound"));
    }
    if let Some((id, key)) = click_sound {
        add(id, s(meta, &format!("/{key}")));
    }
    ui.profile["_uiSoundClickSerial"] = json!(serial);
    sounds
}

// 00453CAB rewinds the shared bonus buffer only when phase two decreases the
// increment. Entering phase one is silent; Escape clears it in phase three.
fn bonus_count_pulse(current: &Value, previous: &Value) -> bool {
    current.is_object()
        && previous.is_object()
        && n(current, "/incrementPhase") == 2
        && current["increment"] != previous["increment"]
}

fn update_sounds(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    let ui_sounds = ui_sounds(c, ui, elapsed_ms);
    if matches!(ui.screen, Screen::Menu | Screen::Profile) {
        // UI clicks have their own visible clock. Entering the menu/profile
        // clears game sounds, while original button cues keep their WAV tail.
        ui.runtime.one_shots = ui_sounds;
        ui.runtime.competition_answer = None;
        return;
    }
    // The visible save/options overlay freezes the current scene's playback
    // position. It must not consume or re-trigger the edge that created a cue.
    if ui.screen != Screen::Game {
        ui.runtime.one_shots.extend(ui_sounds);
        return;
    }
    let previous = &ui.runtime.previous_snapshot;
    let old = &previous["pending"]["state"];
    let st = &snapshot["pending"]["state"];
    let phase = s(st, "/phase");
    let old_phase = s(old, "/phase");
    let game = s(snapshot, "/pending/game");
    let same_module = previous["pending"]["kind"] == snapshot["pending"]["kind"]
        && previous["pending"]["game"] == snapshot["pending"]["game"]
        && previous["nativeView"]["kind"] == snapshot["nativeView"]["kind"];
    let mut sounds = std::mem::take(&mut ui.runtime.one_shots);
    if !same_module {
        // The original warning belongs to the map turn, before any travel,
        // birthday or next native activity; its WAV tail outlives that handoff.
        sounds.retain(|sound| sound.id == "map-low-hp");
    }
    if same_module && game == "fire" {
        // Older web presentation saves used one ID for both thunder objects.
        // Keep the recorded sample/cursor; its resource identifies the buffer.
        for sound in &mut sounds {
            if sound.id == "fire-lightning" {
                for number in [5, 6] {
                    if sound.resource_id == format!("install/fire/sound/gbse0{number}.wav") {
                        sound.id = format!("fire-lightning-{number}");
                        break;
                    }
                }
            }
        }
    }
    if same_module && game == "gas" {
        for sound in &mut sounds {
            for (old_id, number) in [("gas-won", 6), ("gas-loss", 5)] {
                if sound.id == old_id
                    && sound.resource_id == format!("install/sound/gb/gbsb{number:02}.wav")
                {
                    sound.id = format!("gas-cue-{number}");
                }
            }
        }
    }
    // Until verified WAV metadata arrives, playback remains parked at zero.
    advance_cues(c, &mut sounds, elapsed_ms, ui.runtime.device_audio);
    let serial = ui.runtime.frame_number;
    let mut add = |id: &str, path: String| {
        // Hammer targets share four DirectSound objects. Repeated Play calls
        // resume the same unfinished sample; they do not add overlapping voices.
        if id.starts_with("hammer-")
            && let Some(sound) = sounds
                .iter_mut()
                .find(|sound| sound.id == id && sound.resource_id == path)
        {
            sound.paused = false;
            return;
        }
        sounds.retain(|sound| sound.id != id);
        sounds.push(SceneSound {
            id: id.into(),
            resource_id: path,
            restart_serial: serial,
            position_ms: Some(0),
            ..Default::default()
        })
    };
    let native_phase = json!([
        ui.profile["_nativePanel"]["scope"],
        ui.profile["_nativePanel"]["phase"]
    ]);
    if s(snapshot, "/nativeView/kind") == "career"
        && s(&ui.profile, "/_nativePanel/phase") == "accepted"
        && ui.profile["_nativeCuePhase"] != native_phase
    {
        add(
            "native-career-selected",
            s(c.native_ui(), "/career/selectedSound").to_owned(),
        );
    }
    if s(snapshot, "/nativeView/kind") == "statShop"
        && s(previous, "/nativeView/kind") == "statShop"
        && n(snapshot, "/nativeView/purchases") > n(previous, "/nativeView/purchases")
        && ui.runtime.stat_shop_growth.is_none()
    {
        add(
            "native-stat-buy",
            s(c.native_ui(), "/statShop/buySound").to_owned(),
        );
    }
    ui.profile["_nativeCuePhase"] = native_phase;
    if s(snapshot, "/nativeView/kind") == "housing"
        && s(previous, "/nativeView/kind") == "housing"
        && !snapshot["nativeView"]["result"].is_null()
        && previous["nativeView"]["housing"] != snapshot["nativeView"]["housing"]
    {
        add(
            "native-housing-buy",
            s(c.native_housing(), "/buySound").to_owned(),
        );
    }
    let housing_phase = s(&ui.profile, "/_nativePanel/phase").to_owned();
    if s(snapshot, "/nativeView/kind") == "housing"
        && s(&ui.profile, "/_housingAudioPhase") == "gain"
        && housing_phase == "completed"
    {
        add(
            "native-house-acquired",
            s(c.native_housing(), "/houseSound").to_owned(),
        );
    }
    ui.profile["_housingAudioPhase"] = json!(housing_phase);
    let school_phase = s(&ui.profile, "/_nativeSchool/phase").to_owned();
    let old_school = s(&ui.profile, "/_schoolAudioPhase").to_owned();
    if school_phase != old_school {
        if school_phase == "feedback" {
            add(
                "school-answer-result",
                s(
                    c.native_school(),
                    if b(&ui.profile, "/_nativeSchool/correct") {
                        "/sounds/correct"
                    } else {
                        "/sounds/wrong"
                    },
                )
                .to_owned(),
            );
        }
        if school_phase == "resultOpening" && old_school != "resultBlank" {
            add(
                "school-result",
                s(
                    c.native_school(),
                    if n(&ui.profile, "/_nativeSchool/score") >= 60 {
                        "/sounds/win"
                    } else {
                        "/sounds/lost"
                    },
                )
                .to_owned(),
            );
        }
    }
    ui.profile["_schoolAudioPhase"] = json!(school_phase);
    if s(snapshot, "/pending/kind") == "competition"
        && s(previous, "/pending/kind") == "competition"
    {
        if old_phase == "menu" && phase != "menu" {
            add("competition-button", "install/sound/wav/botten.wav".into());
        }
    } else {
        ui.runtime.competition_answer = None;
    }
    if !ui.profile["_nativeQuizKeySound"].is_null()
        && ui.profile["_nativeQuizKeySound"] != ui.profile["_nativeQuizKeySoundSeen"]
    {
        let marker = &ui.profile["_nativeQuizKeySound"];
        let confirm = s(marker, "/kind") == "confirm";
        let prefix = if s(marker, "/screen") == "school" {
            "school"
        } else {
            "competition"
        };
        add(
            &format!(
                "{prefix}-answer-{}",
                if confirm { "confirm" } else { "select" }
            ),
            s(
                c.native_school(),
                if confirm {
                    "/sounds/confirm"
                } else {
                    "/sounds/select"
                },
            )
            .to_owned(),
        );
    }
    ui.profile["_nativeQuizKeySoundSeen"] = ui.profile["_nativeQuizKeySound"].clone();
    if previous["pending"]["game"] == snapshot["pending"]["game"]
        && previous["pending"]["kind"] == snapshot["pending"]["kind"]
    {
        match game {
            "hammer" => {
                // 004560F9 -> 004569BF plays the shared timeout buffer before
                // the score selects either the win or loss animation.
                if s(old, "/phase") == "playing" && ["won", "lost"].contains(&phase) {
                    add("hammer-sound-5", "install/hammer/sound/gbsd05.wav".into());
                }
                for kind in [1usize, 2, 3, 6] {
                    if st["soundEmissions"][kind] != old["soundEmissions"][kind]
                        && st["soundEmissions"][kind].as_u64().unwrap_or(0) != 0
                    {
                        add(
                            &format!("hammer-sound-{kind}"),
                            format!("install/hammer/sound/gbsd{kind:02}.wav"),
                        );
                    }
                }
            }
            _ => {}
        }
        let old_reward = &old["reward"];
        let reward = &st["reward"];
        if same_module && bonus_count_pulse(reward, old_reward) {
            add("bonus-counter", "install/public/bonus/bonus.wav".into());
        }
    }
    if same_module
        && s(snapshot, "/pending/kind") == "battle"
        && game == "ordinary"
        && bonus_count_pulse(&st["bonus"], &old["bonus"])
    {
        // Bonus uses SetCurrentPosition(0), unlike combat's retained-cursor
        // Play calls. Each actual counting pulse replaces this one buffer.
        add(
            "battle-bonus-count",
            "install/public/bonus/bonus.wav".into(),
        );
    }
    let (mut native_plays, mut native_stops) = super::battle::native_audio(c, snapshot, previous);
    if same_module && s(snapshot, "/pending/kind") == "minigame" && game == "fire" {
        // 00451424/00451465, 004501F4 and 00451289 reuse fixed buffers.
        // 00450404/0045040C select two independent thunder objects; Play
        // stops and resumes an unfinished sample without SetCurrentPosition.
        for (key, number) in [("hand", 1), ("shakeActive", 4), ("lossAnimation", 8)] {
            let played = if key == "hand" {
                st[key] != old[key]
            } else {
                b(st, &format!("/{key}")) && !b(old, &format!("/{key}"))
            };
            if played {
                native_plays.push((key.into(), format!("install/fire/sound/gbse0{number}.wav")));
            }
        }
        let number = n(st, "/lightningSound");
        if b(st, "/lightningActive") && !b(old, "/lightningActive") && [5, 6].contains(&number) {
            native_plays.push((
                format!("fire-lightning-{number}"),
                format!("install/fire/sound/gbse0{number}.wav"),
            ));
        }
    }
    if same_module
        && s(snapshot, "/pending/kind") == "minigame"
        && game == "fist"
        && old_phase == "playing"
        && matches!(phase, "playing" | "resultPause")
    {
        // 0040D79C..0040D8DF use fixed Play/Stop buffers without seeking.
        // The final gameplay iteration makes these calls before its Flip and
        // the remaining-seconds test at 0040DD43 enters the result pause.
        let mut play = |id: &str, number: u8| {
            native_plays.push((id.into(), format!("install/fistgame/gbsf{number:02}.wav")))
        };
        match (n(old, "/strikeFrame"), n(st, "/strikeFrame")) {
            (-1, 0) => play("fist-punch", 2),
            (5, 6) => {
                native_stops.push("fist-punch".into());
                play("fist-impact", 3);
            }
            (6, -1) if n(st, "/playerState") == 0 => {
                if n(st, "/targetState") == 6 {
                    play("fist-hit", 4);
                    play("fist-score", 5);
                } else {
                    play("fist-miss", 6);
                }
            }
            (7, -1) => native_stops.push("fist-impact".into()),
            _ => {}
        }
    }
    if s(snapshot, "/pending/kind") == "minigame" && game == "firebee" {
        let new_calls = !same_module
            || if st["soundSerial"].is_number() {
                st["soundSerial"] != old["soundSerial"]
            } else {
                // Preserve the legacy snapshot contract until its next real Play.
                st["clockMs"] != old["clockMs"]
            };
        if new_calls {
            for cue in a(st, "/sounds") {
                if let Some(number @ 3..=7) = cue.as_u64() {
                    // 00445DF0 reuses fixed objects, including repeated calls
                    // within one frame. Empty event arrays do not release them;
                    // 00446CDB destroys the module only after its bonus returns.
                    native_plays.push((
                        format!("firebee-cue-{number}"),
                        format!("install/sound/gb/gbsg{number:02}.wav"),
                    ));
                }
            }
        }
    }
    if game == "tracking"
        && phase == "roundResult"
        && b(st, "/feedbackVisible")
        && !b(st, "/feedbackExit")
    {
        // 00428c12/00428d96 test whether the independent feedback buffer
        // ended before replaying it. Its tail survives the fly-away and the
        // next round; only destruction of the tracking module releases it.
        let name = if st["selected"] == st["target"] {
            "correct"
        } else {
            "wrong"
        };
        let resource = if name == "correct" {
            "gbsc02"
        } else {
            "gbsc03"
        };
        native_plays.push((
            format!("tracking-feedback-{name}"),
            format!("install/sound/gb/{resource}.wav"),
        ));
    }
    if s(snapshot, "/pending/kind") == "competition"
        && phase == "running"
        && (!same_module || st["clockMs"] != old["clockMs"])
    {
        for cue in a(st, "/running/sounds") {
            let name = s(cue, "");
            // 00449DD9 plays the result buffer looped; audio() already owns
            // that track throughout resultPause/podium, so do not duplicate it.
            if name == "result" {
                continue;
            }
            let resource = s(
                &c.rules["competition"]["running"]["rendering"]["sounds"][name],
                "",
            );
            if !resource.is_empty() {
                native_plays.push((format!("competition-running-{name}"), resource.into()));
            }
        }
    }
    for (id, resource) in native_plays {
        if let Some(sound) = sounds
            .iter_mut()
            .find(|sound| sound.id == id && sound.resource_id == resource)
        {
            sound.paused = false;
        } else {
            sounds.retain(|sound| sound.id != id);
            sounds.push(SceneSound {
                id,
                resource_id: resource,
                restart_serial: serial,
                position_ms: Some(0),
                ..Default::default()
            });
        }
    }
    for id in native_stops {
        if let Some(sound) = sounds.iter_mut().find(|sound| sound.id == id) {
            sound.paused = true;
        }
    }
    if s(snapshot, "/pending/kind") == "minigame"
        && game == "gas"
        && st["soundSerial"].is_number()
        && (!same_module || st["soundSerial"] != old["soundSerial"])
    {
        // 004265A0 can Play then Stop the same object in one frame. Preserve
        // order, pre-draw conditions and fixed cursors, including zero-ms ticks.
        // Old snapshots acquire call output only after their next real tick.
        for call in a(st, "/soundCalls") {
            let Some(call) = call.as_i64() else {
                continue;
            };
            let number = call.unsigned_abs();
            if ![2, 4, 5, 6, 9, 10, 11, 13].contains(&number) {
                continue;
            }
            let id = format!("gas-cue-{number}");
            let resource = format!("install/sound/gb/gbsb{number:02}.wav");
            if let Some(sound) = sounds
                .iter_mut()
                .find(|sound| sound.id == id && sound.resource_id == resource)
            {
                sound.paused = call < 0;
            } else if call > 0 {
                sounds.push(SceneSound {
                    id,
                    resource_id: resource,
                    restart_serial: serial,
                    position_ms: Some(0),
                    ..Default::default()
                });
            }
        }
    }
    sounds.extend(ui_sounds);
    ui.runtime.one_shots = sounds;
}

#[cfg(test)]
#[path = "audio_device_clock_tests.rs"]
mod audio_device_clock_tests;

#[cfg(test)]
#[path = "fist_audio_tests.rs"]
mod fist_audio_tests;

#[cfg(test)]
#[path = "fire_audio_tests.rs"]
mod fire_audio_tests;

#[cfg(test)]
#[path = "gas_audio_tests.rs"]
mod gas_audio_tests;

#[cfg(test)]
mod sound_tests {
    use super::*;
    use std::path::PathBuf;
    fn original_sound(resource: &str) -> (Value, u64) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let manifest: Value =
            serde_json::from_slice(&std::fs::read(root.join("assets/manifest.json")).unwrap())
                .unwrap();
        let hash = &manifest["resources"][resource]["sha256"];
        let object = manifest["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["sha256"] == *hash)
            .unwrap();
        let bytes = std::fs::read(root.join(object["path"].as_str().unwrap())).unwrap();
        let wave = crate::audio::WaveInfo::parse(&bytes).unwrap();
        let duration = wave.duration();
        let milliseconds = duration.as_millis() as u64
            + u64::from(!duration.subsec_nanos().is_multiple_of(1_000_000));
        assert!(
            milliseconds > 32,
            "The real punch WAV must span multiple displayed frames"
        );
        (
            json!({"_audioDurations":{(resource):milliseconds}}),
            milliseconds,
        )
    }
    fn original_punch() -> (Value, u64) {
        original_sound("install/fistgame/gbsf02.wav")
    }
    fn state(frame: i32) -> Value {
        json!({"pending":{"kind":"minigame","game":"fist","state":{"phase":"playing","strikeFrame":frame,"playerState":0}}})
    }
    fn playing() -> PresentationState {
        let mut ui = PresentationState::default();
        ui.screen = Screen::Game;
        ui.runtime.frame_number = 1;
        ui.runtime.previous_snapshot = state(-1);
        ui
    }
    fn sound_step(c: &SceneContent<'_>, ui: &mut PresentationState, snapshot: &Value, dt: u32) {
        ui.runtime.frame_number += 1;
        update_sounds(c, snapshot, ui, dt);
        ui.runtime.previous_snapshot = snapshot.clone();
    }
    #[test]
    fn native_battle_buffers_keep_real_pcm_tail_and_stop_resume_cursor() {
        let resource = "install/sound/wav/card01.wav";
        let (manifest, duration) = original_sound(resource);
        let rules = json!({"battle":{"rendering":{"sounds":{"card":resource}}}});
        let c = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &rules,
        };
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        let mut snapshot = json!({"pending":{"kind":"battle","game":"ordinary","state":{"clockMs":16,"phase":"playing","sounds":["card"]}}});
        sound_step(&c, &mut ui, &snapshot, 16);
        let first = ui.runtime.one_shots[0].clone();
        assert_eq!(first.id, "battle-cue-card");
        assert_eq!(first.position_ms, Some(0));
        snapshot["pending"]["state"]["clockMs"] = json!(32);
        snapshot["pending"]["state"]["sounds"] = json!([]);
        sound_step(&c, &mut ui, &snapshot, 16);
        assert_eq!(
            ui.runtime.one_shots[0].position_ms,
            Some(16),
            "cleared per-tick events must not cut the PCM tail"
        );
        snapshot["pending"]["state"]["clockMs"] = json!(48);
        snapshot["pending"]["state"]["sounds"] = json!(["card"]);
        sound_step(&c, &mut ui, &snapshot, 16);
        assert_eq!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
        assert_eq!(
            ui.runtime.one_shots[0].position_ms,
            Some(32),
            "native Play does not rewind a live buffer"
        );
        snapshot["pending"]["state"]["clockMs"] = json!(49);
        snapshot["pending"]["state"]["sounds"] = json!([]);
        snapshot["pending"]["state"]["soundStops"] = json!(["card"]);
        sound_step(&c, &mut ui, &snapshot, 1);
        assert!(ui.runtime.one_shots[0].paused);
        let paused = ui.runtime.one_shots[0].position_ms;
        snapshot["pending"]["state"]["clockMs"] = json!(6049);
        snapshot["pending"]["state"]["soundStops"] = json!([]);
        sound_step(&c, &mut ui, &snapshot, 6000);
        assert_eq!(
            ui.runtime.one_shots[0].position_ms, paused,
            "Stop preserves the play cursor"
        );
        snapshot["pending"]["state"]["clockMs"] = json!(6050);
        snapshot["pending"]["state"]["sounds"] = json!(["card"]);
        sound_step(&c, &mut ui, &snapshot, 1);
        assert!(!ui.runtime.one_shots[0].paused);
        assert_eq!(ui.runtime.one_shots[0].position_ms, paused);
        assert_eq!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
        // An unchanged snapshot must not replay an already-consumed call.
        sound_step(&c, &mut ui, &snapshot, duration as u32);
        assert!(ui.runtime.one_shots.is_empty());
        snapshot["pending"]["state"]["clockMs"] = json!(7000);
        sound_step(&c, &mut ui, &snapshot, 1);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(0));
        assert_ne!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
        sound_step(&c, &mut ui, &json!({"pending":null}), 1);
        assert!(
            ui.runtime.one_shots.is_empty(),
            "destroying the native module releases its buffers"
        );
    }
    #[test]
    fn native_final_and_running_calls_outlive_their_single_event_frame() {
        for (kind, game, resource, expected_id) in [
            (
                "battle",
                "final",
                "install/sound/v1/boing.wav",
                "final-cue-install/sound/v1/boing.wav",
            ),
            (
                "competition",
                "",
                "install/sound/hv/hvs09.wav",
                "competition-running-launch",
            ),
        ] {
            let (manifest, duration) = original_sound(resource);
            let rules: Value =
                serde_json::from_str(include_str!("../../../../assets/catalog/rules.json"))
                    .unwrap();
            let c = SceneContent {
                manifest: &manifest,
                maps: &Value::Null,
                rules: &rules,
            };
            let mut ui = PresentationState {
                screen: Screen::Game,
                ..Default::default()
            };
            let mut snapshot = json!({"pending":{"kind":kind,"game":game,"state":{"clockMs":16,"phase":"running","sounds":[resource],"running":{"sounds":["launch"]}}}});
            sound_step(&c, &mut ui, &snapshot, 16);
            assert_eq!(ui.runtime.one_shots[0].id, expected_id);
            snapshot["pending"]["state"]["clockMs"] = json!(32);
            snapshot["pending"]["state"]["sounds"] = json!([]);
            snapshot["pending"]["state"]["running"]["sounds"] = json!([]);
            sound_step(&c, &mut ui, &snapshot, 16);
            assert_eq!(ui.runtime.one_shots[0].position_ms, Some(16));
            assert_eq!(
                super::super::compose(&c, &snapshot, &ui)
                    .sounds
                    .iter()
                    .filter(|s| s.id == expected_id)
                    .count(),
                1
            );
            sound_step(&c, &mut ui, &snapshot, (duration - 17) as u32);
            assert_eq!(ui.runtime.one_shots[0].position_ms, Some(duration - 1));
            sound_step(&c, &mut ui, &snapshot, 1);
            assert!(ui.runtime.one_shots.is_empty());
        }
    }
    #[test]
    fn native_tracking_feedback_tail_survives_the_next_round_and_loop_buffers_keep_their_identity()
    {
        let resource = "install/sound/gb/gbsc02.wav";
        let (manifest, duration) = original_sound(resource);
        let c = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        let mut snapshot = json!({"pending":{"kind":"minigame","game":"tracking","state":{"clockMs":16,"phase":"roundResult","round":1,"selected":0,"target":0,"feedbackVisible":true,"feedbackExit":false}}});
        sound_step(&c, &mut ui, &snapshot, 16);
        let first = ui.runtime.one_shots[0].clone();
        assert_eq!(first.id, "tracking-feedback-correct");
        snapshot["pending"]["state"]["clockMs"] = json!(32);
        snapshot["pending"]["state"]["feedbackExit"] = json!(true);
        sound_step(&c, &mut ui, &snapshot, 16);
        snapshot["pending"]["state"]["clockMs"] = json!(48);
        snapshot["pending"]["state"]["phase"] = json!("reveal");
        snapshot["pending"]["state"]["round"] = json!(2);
        sound_step(&c, &mut ui, &snapshot, 16);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(32));
        assert_eq!(ui.runtime.one_shots[0].restart_serial, first.restart_serial);
        for (phase, ambient, shuffle) in [
            ("reveal", false, true),
            ("shuffleWait", true, true),
            ("shuffle", true, false),
            ("choose", false, true),
            ("summary", true, true),
        ] {
            snapshot["pending"]["state"]["phase"] = json!(phase);
            let frame = super::super::compose(&c, &snapshot, &ui);
            for (id, paused) in [("tracking-ambient", ambient), ("tracking-shuffle", shuffle)] {
                let sound = frame.sounds.iter().find(|sound| sound.id == id).unwrap();
                assert_eq!(sound.paused, paused, "{phase} {id}");
                assert_eq!(
                    sound.restart_serial, 0,
                    "round changes must not recreate native buffers"
                );
                assert!(sound.looped);
                assert!(
                    !sound.preserve_cursor,
                    "loop policy is independent of native one-shots"
                );
            }
            assert!(
                frame
                    .sounds
                    .iter()
                    .any(|sound| sound.id == first.id && sound.preserve_cursor)
            );
        }
        sound_step(&c, &mut ui, &snapshot, (duration - 33) as u32);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(duration - 1));
        sound_step(&c, &mut ui, &snapshot, 1);
        assert!(ui.runtime.one_shots.is_empty());
    }
    #[test]
    fn saved_one_shot_and_payroll_keep_their_initial_positions_without_changing_map_policy() {
        // Old containers do not have the playback-policy field. Composition,
        // rather than a new-trigger-only migration, must apply the policy.
        let saved: SceneSound = serde_json::from_value(json!({
            "id":"saved-native-buffer","resource_id":"install/sound/gb/gbsc02.wav",
            "looped":false,"paused":true,"position_ms":321,"restart_serial":7
        }))
        .unwrap();
        assert!(!saved.preserve_cursor);
        let mut ui = PresentationState {
            screen: Screen::Game,
            ..Default::default()
        };
        ui.runtime.one_shots.push(saved);
        ui.runtime.sequence = Some(NativeSequence {
            snapshot: Value::Null,
            cues: std::collections::VecDeque::from([NativeCue {
                kind: "mastered".into(),
                elapsed_ms: 456,
                serial: 8,
                ..Default::default()
            }]),
        });
        let rules = json!({"stages":[{"id":0,"musicPath":"cd/data/music/park.wav"}]});
        let c = SceneContent {
            manifest: &Value::Null,
            maps: &Value::Null,
            rules: &rules,
        };
        let frame = super::super::compose(&c, &Value::Null, &ui);
        let saved = frame
            .sounds
            .iter()
            .find(|sound| sound.id == "saved-native-buffer")
            .unwrap();
        assert!(saved.preserve_cursor);
        assert!(saved.paused);
        assert_eq!((saved.position_ms, saved.restart_serial), (Some(321), 7));
        let payroll = frame
            .sounds
            .iter()
            .find(|sound| sound.id == "payroll-levelup")
            .unwrap();
        assert!(payroll.preserve_cursor);
        assert_eq!(
            (payroll.position_ms, payroll.restart_serial),
            (Some(456), 8)
        );
        let mut map = SceneFrame::default();
        super::super::map::music(&mut map, &c, &json!({"life":{"stage":0}}));
        assert_eq!(map.sounds.len(), 1);
        assert_eq!(map.sounds[0].id, "map-music");
        assert!(map.sounds[0].looped);
        assert!(!map.sounds[0].preserve_cursor);
    }
    #[test]
    fn shell_cues_follow_original_menu_load_and_options_call_sites() {
        let profile: Value = serde_json::from_str(include_str!(
            "../../../../assets/catalog/native-profile.json"
        ))
        .unwrap();
        let manifest = json!({"_nativeProfile":profile});
        let c = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        for (screen, id, main_load, expected) in [
            (Screen::Menu, "menu-0", false, Some("btndown")),
            (Screen::Menu, "menu-3", false, Some("btndown")),
            (Screen::Profile, "profile-name", false, Some("btndown")),
            (Screen::Profile, "profile-confirm", false, Some("btndown")),
            (
                Screen::MainOptions,
                "main-options-back",
                false,
                Some("btndown"),
            ),
            (Screen::MainOptions, "length-130", false, None),
            (Screen::MainOptions, "volume-20", false, None),
            (Screen::Saves, "save-slot-0", true, Some("btnmove")),
            (Screen::Saves, "save-previous", true, Some("btnmove")),
            (Screen::Saves, "save-next", true, Some("btnmove")),
            (Screen::Saves, "load-selected", true, Some("btndown")),
            (Screen::Saves, "save-back", true, Some("btndown")),
            (Screen::Saves, "save-import", true, None),
            (Screen::Saves, "save-slot-0", false, None),
            (Screen::Saves, "load-selected", false, None),
            (Screen::Saves, "save-back", false, None),
            (Screen::Options, "options-back", false, None),
            (Screen::Help, "help-exit", false, None),
            (Screen::ExitConfirm, "confirm-yes", false, None),
            (Screen::Saves, "confirm-no", true, None),
        ] {
            let mut ui = PresentationState::default();
            // The click may navigate away before the audio clock consumes it.
            ui.screen = Screen::Game;
            ui.profile["_uiClickScreen"] = json!(screen);
            ui.profile["_uiClickMainLoad"] = json!(main_load);
            ui.profile["_uiClickControl"] = json!(id);
            ui.profile["_uiClickSerial"] = json!(1);
            let sounds = ui_sounds(&c, &mut ui, 0);
            assert_eq!(
                sounds.len(),
                usize::from(expected.is_some()),
                "{screen:?} {id}"
            );
            if let Some(name) = expected {
                assert_eq!(
                    sounds[0].resource_id,
                    format!("install/wav/{name}.wav"),
                    "{screen:?} {id}"
                );
            }
            assert!(
                ui_sounds(&c, &mut ui, 0).is_empty(),
                "each input serial is consumed once"
            );
        }
        for (screen, id, audible) in [
            (Screen::Menu, "menu-0", true),
            (Screen::Profile, "profile-name", true),
            (Screen::Profile, "profile-confirm", false),
            (Screen::MainOptions, "main-options-back", false),
            (Screen::Saves, "save-slot-0", false),
            (Screen::Saves, "save-back", false),
            (Screen::Options, "options-back", false),
            (Screen::Help, "help-exit", false),
        ] {
            let mut ui = PresentationState {
                screen,
                hover: Some(id.into()),
                ..Default::default()
            };
            let sounds = ui_sounds(&c, &mut ui, 0);
            assert_eq!(sounds.len(), usize::from(audible), "{screen:?} hover {id}");
            if audible {
                assert_eq!(sounds[0].resource_id, "install/wav/btnmove.wav");
            }
        }
        let mut ui = PresentationState {
            screen: Screen::Profile,
            pressed: Some("profile-confirm".into()),
            ..Default::default()
        };
        assert!(
            ui_sounds(&c, &mut ui, 0).is_empty(),
            "a press without a committed action is silent"
        );
    }
    #[test]
    fn original_profile_cues_keep_real_wav_lifetimes_and_confirm_survives_entering_game() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut manifest: Value =
            serde_json::from_slice(&std::fs::read(root.join("assets/manifest.json")).unwrap())
                .unwrap();
        let profile: Value = serde_json::from_slice(
            &std::fs::read(root.join("assets/catalog/native-profile.json")).unwrap(),
        )
        .unwrap();
        let mut durations = serde_json::Map::new();
        for key in ["hoverSound", "clickSound"] {
            let resource = s(&profile, &format!("/{key}"));
            let sha = &manifest["resources"][resource]["sha256"];
            let object = a(&manifest, "/objects")
                .iter()
                .find(|v| v["sha256"] == *sha)
                .unwrap();
            let bytes = std::fs::read(root.join(s(object, "/path"))).unwrap();
            let d = crate::audio::WaveInfo::parse(&bytes).unwrap().duration();
            let duration =
                d.as_millis() as u64 + u64::from(!d.subsec_nanos().is_multiple_of(1_000_000));
            assert!(duration > 16);
            durations.insert(resource.into(), json!(duration));
        }
        manifest["_nativeProfile"] = profile;
        manifest["_audioDurations"] = Value::Object(durations);
        let c = SceneContent {
            manifest: &manifest,
            maps: &Value::Null,
            rules: &Value::Null,
        };
        let mut ui = PresentationState {
            screen: Screen::Profile,
            hover: Some("profile-name".into()),
            ..Default::default()
        };
        ui.runtime.frame_number = 1;
        update_sounds(&c, &Value::Null, &mut ui, 16);
        let hover = ui.runtime.one_shots[0].clone();
        assert_eq!(hover.id, "ui-profile-hover");
        assert_eq!(hover.position_ms, Some(0));
        update_sounds(&c, &Value::Null, &mut ui, 16);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(16));
        assert_eq!(ui.runtime.one_shots[0].restart_serial, hover.restart_serial);
        ui.hover = Some("profile-confirm".into());
        update_sounds(&c, &Value::Null, &mut ui, 1);
        assert_eq!(
            ui.runtime.one_shots[0].restart_serial, hover.restart_serial,
            "Original confirm has no nine-button hover cue"
        );
        // A down/up inside one physical Bevy frame leaves pressed=None. The
        // source input serial must still create exactly one confirmation cue.
        ui.profile["_uiClickControl"] = json!("profile-confirm");
        ui.profile["_uiClickSerial"] = json!(1);
        ui.runtime.frame_number = 2;
        ui.screen = Screen::Game;
        update_sounds(&c, &state(0), &mut ui, 1);
        let click = ui
            .runtime
            .one_shots
            .iter()
            .find(|v| v.id == "ui-profile-click")
            .unwrap()
            .clone();
        assert_eq!(click.position_ms, Some(0));
        let mut restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        update_sounds(&c, &state(0), &mut restored, 16);
        assert_eq!(
            restored
                .runtime
                .one_shots
                .iter()
                .find(|v| v.id == click.id)
                .unwrap()
                .position_ms,
            Some(16)
        );
        restored.screen = Screen::Saves;
        update_sounds(&c, &state(0), &mut restored, 1);
        assert_eq!(
            restored
                .runtime
                .one_shots
                .iter()
                .find(|v| v.id == click.id)
                .unwrap()
                .position_ms,
            Some(17),
            "Native UI WAV tails continue while the save panel is visible"
        );
        restored.screen = Screen::Menu;
        let duration = manifest["_audioDurations"][&click.resource_id]
            .as_u64()
            .unwrap();
        update_sounds(&c, &state(0), &mut restored, (duration - 18) as u32);
        assert!(restored.runtime.one_shots.iter().any(|v| v.id == click.id));
        update_sounds(&c, &state(0), &mut restored, 1);
        assert!(
            !restored.runtime.one_shots.iter().any(|v| v.id == click.id),
            "The original WAV must expire exactly at its verified duration"
        );
    }
    #[test]
    fn unchanged_revision_sound_edges_keep_the_verified_wav_lifetime() {
        let (manifest, duration) = original_punch();
        let empty = Value::Null;
        let c = SceneContent {
            manifest: &manifest,
            maps: &empty,
            rules: &empty,
        };
        let mut next = state(0);
        next["revision"] = json!(7);
        next["lastSeq"] = json!(12);
        let mut ui = playing();
        ui.runtime.previous_snapshot["revision"] = json!(7);
        ui.runtime.previous_snapshot["lastSeq"] = json!(12);
        update_presentation(&c, &next, &mut ui, 16);
        assert_eq!(ui.runtime.one_shots.len(), 1);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(0));
        assert_eq!(ui.runtime.previous_snapshot, next);
        let serial = ui.runtime.one_shots[0].restart_serial;
        update_presentation(&c, &next, &mut ui, 16);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(16));
        assert_eq!(ui.runtime.one_shots[0].restart_serial, serial);
        update_presentation(&c, &next, &mut ui, (duration - 17) as u32);
        assert_eq!(ui.runtime.one_shots[0].position_ms, Some(duration - 1));
        update_presentation(&c, &next, &mut ui, 1);
        assert!(ui.runtime.one_shots.is_empty());
    }
    #[test]
    fn save_options_freeze_cues_and_restored_cues_resume_without_retriggering() {
        let (manifest, _) = original_punch();
        let empty = Value::Null;
        let c = SceneContent {
            manifest: &manifest,
            maps: &empty,
            rules: &empty,
        };
        let next = state(0);
        let mut ui = playing();
        update_sounds(&c, &next, &mut ui, 16);
        ui.runtime.previous_snapshot = next.clone();
        for screen in [Screen::Saves, Screen::Options] {
            ui.screen = screen;
            update_sounds(&c, &next, &mut ui, 60000);
            assert_eq!(ui.runtime.one_shots[0].position_ms, Some(0));
        }
        let mut restored: PresentationState =
            serde_json::from_value(serde_json::to_value(&ui).unwrap()).unwrap();
        restored.screen = Screen::Game;
        update_sounds(&c, &next, &mut restored, 17);
        assert_eq!(restored.runtime.one_shots[0].position_ms, Some(17));
        assert_eq!(restored.runtime.one_shots[0].restart_serial, 1);
        restored.runtime.previous_snapshot = state(-1);
        restored.runtime.frame_number = 2;
        update_sounds(&c, &next, &mut restored, 17);
        assert_eq!(restored.runtime.one_shots.len(), 1);
        assert_eq!(restored.runtime.one_shots[0].position_ms, Some(34));
        assert_eq!(restored.runtime.one_shots[0].restart_serial, 1);
        restored.runtime.previous_snapshot = next.clone();
        let other = json!({"pending":{"kind":"minigame","game":"hammer","state":{"phase":"help"}}});
        update_sounds(&c, &other, &mut restored, 1);
        assert!(restored.runtime.one_shots.is_empty());
        for screen in [Screen::Menu, Screen::Profile] {
            restored.runtime.previous_snapshot = state(-1);
            restored.screen = Screen::Game;
            update_sounds(&c, &next, &mut restored, 1);
            assert!(!restored.runtime.one_shots.is_empty());
            restored.screen = screen;
            update_sounds(&c, &next, &mut restored, 1);
            assert!(restored.runtime.one_shots.is_empty());
        }
    }
}

pub(super) fn update_animations(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    if ui.screen == Screen::Profile && b(&ui.profile, "/_nameDialog") {
        return;
    }
    super::native_tracking::begin_clock_update(c, snapshot, ui, elapsed_ms);
    if s(snapshot, "/pending/game") == "tracking"
        && ["help", "shuffleWait"].contains(&s(snapshot, "/pending/state/phase"))
    {
        // 00429240 and Sleep(1000) do not call the actor FLC updaters.
        // Keep their objects and wall-clock deadlines for the first return frame.
        for (id, clock) in &mut ui.runtime.animations {
            if id.starts_with("tracking-") {
                clock.elapsed_ms = clock.elapsed_ms.saturating_add(u64::from(elapsed_ms));
            }
        }
        return;
    }
    let frame = super::compose(c, snapshot, ui);
    let item_shop = ui.screen == Screen::Game && s(snapshot, "/nativeView/kind") == "itemShop";
    let shelf = item_shop
        && frame
            .controls
            .iter()
            .any(|control| control.native_held && control.id.starts_with("native-item-"));
    let shelf_hover = if shelf {
        frame
            .sprites
            .iter()
            .find(|sprite| sprite.id.starts_with("native-item-") && !sprite.playback_paused)
            .map(|sprite| sprite.x)
    } else {
        None
    };
    let mut alive = std::collections::BTreeSet::new();
    let n1_indicator = super::map::n1_indicator(snapshot).map(|(id, _)| id);
    for sprite in frame.sprites {
        let Some(playback) = sprite.playback.as_ref() else {
            continue;
        };
        alive.insert(sprite.id.clone());
        if super::native_tracking::update_owned_clock(c, snapshot, ui, &sprite) {
            continue;
        }
        if sprite.id == REINCARNATION_CURSOR
            && !ui.runtime.animations.contains_key(REINCARNATION_CURSOR)
        {
            // The first complete choice submission owns the cursor's time origin.
            continue;
        }
        if n1_indicator == Some(sprite.id.as_str())
            && !ui.runtime.animations.contains_key(&sprite.id)
        {
            // The first complete N1 draw presents frame zero and establishes
            // its tick origin. Time from the preceding scene cannot advance it.
            continue;
        }
        let bonus =
            sprite.id == "bonus-animation" || sprite.id.starts_with("battle-bonus-animation-");
        let shelf_item = shelf && sprite.id.starts_with("native-item-");
        let clock = ui.runtime.animations.entry(sprite.id).or_default();
        let new_resource = clock.resource != sprite.resource_id;
        if new_resource {
            *clock = AnimationClock {
                resource: sprite.resource_id.clone(),
                initial: true,
                ..Default::default()
            };
        } else if bonus && clock.initial {
            // Older captures already displayed frame zero while their generic
            // initial flag meant "not yet advanced". Keep that elapsed deadline.
            clock.initial = false;
        }
        if shelf_item {
            // 0043A530 resets the other slots before polling and again on a
            // new hit. Leaving for empty space draws the old slot once more.
            let slot = Some(sprite.x);
            if slot != ui.runtime.item_shop_hover_x || shelf_hover.is_some() && shelf_hover != slot
            {
                clock.frame = 0;
            }
        }
        let frames = sprite
            .frame_count
            .unwrap_or_else(|| n(&c.media(&sprite.resource_id), "/frameCount").max(1) as u32);
        if clock.finished {
            continue;
        }
        clock.elapsed_ms = clock.elapsed_ms.saturating_add(u64::from(elapsed_ms));
        if sprite.playback_paused {
            continue;
        }
        let interval = u64::from(playback.interval_ms.max(1));
        let max = playback.max_advances.max(1);
        let mut advances = 0;
        if clock.initial && playback.immediate {
            clock.initial = false;
            clock.elapsed_ms = 0;
            continue;
        }
        while clock.elapsed_ms > interval && advances < max {
            clock.elapsed_ms = if max == 1 {
                0
            } else {
                clock.elapsed_ms - interval
            };
            clock.initial = false;
            advances += 1;
            if playback.once && clock.frame + 1 >= frames {
                clock.finished = true;
                break;
            }
            clock.frame = (clock.frame + 1) % frames;
            if playback.once && clock.frame + 1 == frames {
                clock.finished = true;
            }
        }
        if clock.finished && sprite.resource_id == "install/gbs/gbu12.flc" {
            ui.runtime.tracking_transformed = true;
        }
    }
    if ui.runtime.stat_shop_growth.is_some() {
        // The blocking growth loop does not update either Back animation.
        for (id, clock) in &mut ui.runtime.animations {
            if id.starts_with("native-back-") {
                clock.elapsed_ms = clock.elapsed_ms.saturating_add(u64::from(elapsed_ms));
                alive.insert(id.clone());
            }
        }
    }
    if shelf || !item_shop {
        ui.runtime.item_shop_hover_x = shelf_hover;
    }
    let quiz_selection_owned = ui.screen == Screen::Game
        && s(snapshot, "/pending/kind") == "competition"
        && matches!(
            s(snapshot, "/pending/state/phase"),
            "quizQuestion" | "quizFeedback"
        );
    ui.runtime.animations.retain(|id, clock| {
        if alive.contains(id) {
            return true;
        }
        if item_shop && id.starts_with("native-item-") {
            // Category changes and the modal result leave the FLC objects
            // alive. 004585A0 resets the frame number but never its deadline.
            clock.elapsed_ms = clock.elapsed_ms.saturating_add(u64::from(elapsed_ms));
            return true;
        }
        if quiz_selection_owned && id == super::competition::QUIZ_SELECTION {
            clock.elapsed_ms = clock.elapsed_ms.saturating_add(u64::from(elapsed_ms));
            return true;
        }
        false
    });
}
