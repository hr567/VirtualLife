use virtual_life_core::competition::CompetitionAnimation;
use virtual_life_core::competition::CompetitionRules;
use virtual_life_core::competition_run::*;
use virtual_life_core::rng::ReplayRng;
fn rules() -> CompetitionRules {
    let value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    serde_json::from_value(value["competition"].clone()).unwrap()
}
fn track(animation: &CompetitionAnimation) -> serde_json::Value {
    serde_json::json!([
        animation.frame,
        animation.last_tick,
        u8::from(animation.initial_frame),
        animation.interval
    ])
}
#[test]
fn complete_running_contests_match_original_x86() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-running.json")).unwrap();
    let rules = rules();
    for (case_index, case) in data["cases"].as_array().unwrap().iter().enumerate() {
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        let mut game = RunningContest::new(
            case["stage"].as_i64().unwrap() as i16,
            case["sex"].as_u64().unwrap() as usize,
            case["stamina"].as_i64().unwrap() as i16,
            &rules,
            &mut rng,
            case["start"].as_u64().unwrap() as u32,
        );
        for (frame_index, frame) in case["frames"].as_array().unwrap().iter().enumerate() {
            game.input(
                frame["left"].as_bool().unwrap(),
                frame["right"].as_bool().unwrap(),
            );
            game.tick(frame["time"].as_u64().unwrap() as u32);
            let mut tracks = serde_json::Map::new();
            let mut names = std::collections::HashMap::new();
            for (actor_index, actor) in game.actors.iter().enumerate() {
                for (phase, animation) in actor.iter().enumerate() {
                    let name = format!("actor{actor_index}_{phase}");
                    tracks.insert(name.clone(), track(animation));
                    names.insert(animation.resource.as_str(), name);
                }
            }
            for (name, animation) in [
                ("track", &game.track),
                ("launch", &game.launch),
                ("flight", &game.flight),
                ("handAnimation", &game.hand_animation),
                ("host", &game.host),
                ("podium", &game.podium),
                ("podium0", &game.podium_places[0]),
                ("podium1", &game.podium_places[1]),
                ("podium2", &game.podium_places[2]),
            ] {
                tracks.insert(name.into(), track(animation));
                names.insert(animation.resource.as_str(), name.into());
            }
            let phase = match game.phase {
                RunningPhase::Preparing => 0,
                RunningPhase::Running => 1,
                RunningPhase::Finishing => 2,
                RunningPhase::ResultPause => 3,
                _ => 4,
            };
            let value = serde_json::json!({"phase":phase,"contestant":game.contestant,"rank":game.rank,"hand":game.hand,"podiumPlace":game.podium_place,"interval":game.interval,
                "counter":game.counter,"phaseSince":game.phase_since,"finished":u8::from(game.phase==RunningPhase::Finished),"times":game.times,"opponentIntervals":game.opponent_intervals,
                "tracks":tracks,"layers":game.layers.iter().map(|animation|serde_json::json!([names[animation.resource.as_str()],animation.frame])).collect::<Vec<_>>(),"sounds":game.sounds,"rngState":rng.state,"rngDraws":rng.draws});
            for (field_index, field) in data["fields"].as_array().unwrap().iter().enumerate() {
                let key = field.as_str().unwrap();
                assert_eq!(
                    value[key], frame["after"][field_index],
                    "case{case_index} frame{frame_index} {key}"
                );
            }
        }
    }
}
#[test]
fn save_preserves_inputs_and_fourth_place_original_prize() {
    let mut rng = ReplayRng::new(42);
    let mut game = RunningContest::new(3, 0, 300, &rules(), &mut rng, 0);
    game.input(true, false);
    let mut restored: RunningContest =
        serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    for now in (16..5000).step_by(16) {
        game.tick(now);
        restored.tick(now);
        assert_eq!(game, restored);
    }
    game.contestant = 3;
    game.phase = RunningPhase::Finishing;
    game.actors[3][2].frame = game.actors[3][2].frame_count - 1;
    game.actors[3][2].last_tick = 5000;
    game.times = [999, 100, 200, 0];
    game.counter = 300;
    game.tick(5000);
    assert_eq!(game.rank, 3);
    assert_eq!(game.place, 0);
    assert_eq!(game.prize, 850);
    let mut queued = RunningContest::new(3, 0, 300, &rules(), &mut rng, 0);
    queued.phase = RunningPhase::Running;
    queued.interval = 250;
    queued.input(true, false);
    queued.input(false, true);
    queued.tick(16);
    assert_eq!((queued.hand, queued.interval), (1, 51));
    queued.tick(32);
    assert_eq!((queued.hand, queued.interval), (1, 52));
}
