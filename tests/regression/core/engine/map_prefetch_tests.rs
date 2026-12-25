//! Whole-roll terrain prefetch must precede intermediate blocking effects.
use super::*;

fn started() -> GameSession {
    let read = |name: &str| -> Value {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        serde_json::from_slice(
            &virtual_life_integration::read(root.join(format!("assets/catalog/{name}.json")))
                .unwrap(),
        )
        .unwrap()
    };
    let mut content = read("maps");
    for name in ["events", "rules", "questionnaires"] {
        content[name] = read(name);
    }
    let mut session = GameSession::from_content(content).unwrap();
    assert!(
        session
            .send(GameCommand::NewGame {
                seq: 0,
                seed: 1,
                length_preset: None,
                profile: Profile {
                    name: "地图预载".into(),
                    sex: "male".into(),
                    birth_month: 1,
                    birth_day: 1,
                    blood_type: "A".into()
                },
            })
            .ok
    );
    session
}

fn put_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// Controlled original-save input, then only public gameplay commands. These
/// coordinates are fixed single-link paths in the original MMI files. Neither
/// the movement planner nor the emitted events compute the expected route.
fn native_position(
    session: &mut GameSession,
    case: &str,
    map_id: &str,
    coordinates: [(i32, i32); 3],
) -> [usize; 3] {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../fixtures/original-save.json")).unwrap();
    let source = fixtures["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == case)
        .unwrap();
    let hex = source["bytesHex"].as_str().unwrap();
    let mut bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect();
    let map = session.maps.iter().find(|map| map.id == map_id).unwrap();
    let indices =
        coordinates.map(|(row, column)| map.tile_index(&Coordinate { row, column }).unwrap());
    for at in 0..2 {
        assert_eq!(
            map.chips[indices[at]].next,
            vec![Coordinate {
                row: coordinates[at + 1].0,
                column: coordinates[at + 1].1
            }]
        );
    }
    let source_node =
        &map.extra["legacySections"][format!("Chip_{}_{}", coordinates[0].0, coordinates[0].1)];
    // The original 13-word chip record is stored verbatim at .n2 offset 0xd0.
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
    for (index, key) in fields.into_iter().enumerate() {
        put_i32(
            &mut bytes,
            0xd0 + index * 4,
            source_node[key]["signed"][0].as_i64().unwrap() as i32,
        );
    }
    put_i32(&mut bytes, 0x110, coordinates[0].0);
    put_i32(&mut bytes, 0x114, coordinates[0].1);
    put_i32(&mut bytes, 0xc4, 0); // The load-selection flag is independent of the saved entry bit.
    let response = session.restore_native_save(&bytes);
    assert!(response.ok, "{:?}", response.error);
    assert_eq!(response.snapshot.tile_id, Some(indices[0]));
    assert!(
        session
            .send(GameCommand::Cheat {
                seq: 0,
                code: "workstar".into()
            })
            .ok
    );
    indices
}

fn events(response: &GameResponse) -> Vec<Value> {
    assert!(response.ok, "{:?}", response.error);
    response
        .events
        .iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .collect()
}

#[test]
fn dice_prefetch_plan_contains_unplayed_suffix_while_allocation_is_pending() {
    let mut session = started();
    let [from, reward, destination] = native_position(
        &mut session,
        "stage-2",
        "park",
        [(18, 17), (19, 18), (20, 17)],
    );
    let before_draws = session.state.rng.draws;
    let response = session.send(GameCommand::RollDice {
        seq: 0,
        value: Some(2),
    });
    let first_events = events(&response);
    assert_eq!(
        response.snapshot.pending.as_ref().unwrap()["kind"],
        "allocation"
    );
    assert_eq!(response.snapshot.tile_id, Some(reward));
    let moves: Vec<_> = first_events
        .iter()
        .filter(|event| event["type"] == "moved")
        .collect();
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0]["tiles"], json!([reward]));
    assert_eq!(
        session.state.rng.draws - before_draws,
        1,
        "the forced die and the native entry link consume no draw; the second link draws before the pause"
    );
    assert_eq!(first_events[0]["type"], "diceRolled");
    assert_eq!(first_events[0]["entryStep"], true);
    assert_eq!(first_events[0]["fromTileId"], from);
    assert_eq!(
        first_events[0]["plannedTiles"],
        json!([reward, destination]),
        "the renderer needs the whole route before allocation resumes the second segment"
    );

    let allocations =
        serde_json::from_value(response.snapshot.pending.unwrap()["defaults"].clone()).unwrap();
    let resumed = session.send(GameCommand::AllocateStats {
        seq: 0,
        allocations,
    });
    let resumed_events = events(&resumed);
    let following = resumed_events
        .iter()
        .find(|event| event["type"] == "moved")
        .unwrap();
    assert_eq!(following["fromTileId"], reward);
    assert_eq!(following["tiles"], json!([destination]));
    assert_eq!(resumed.snapshot.tile_id, Some(destination));
    assert!(
        !resumed_events
            .iter()
            .any(|event| event["type"] == "diceRolled")
    );
    assert!(!session.state.native_load_entry_pending);
    assert!(
        !session.save().contains("plannedTiles"),
        "prefetch metadata must not create persistent state"
    );
}

#[test]
fn dice_prefetch_plan_precedes_passing_payday_and_keeps_the_roll_origin() {
    let mut session = started();
    let [from, payday, destination] = native_position(
        &mut session,
        "stage-6",
        "social",
        [(9, 24), (10, 23), (9, 22)],
    );
    let response = session.send(GameCommand::RollDice {
        seq: 0,
        value: Some(2),
    });
    let emitted = events(&response);
    let payday_index = emitted
        .iter()
        .position(|event| event["type"] == "payday")
        .unwrap();
    assert_eq!(emitted[payday_index]["landed"], false);
    let before = emitted[..payday_index]
        .iter()
        .find(|event| event["type"] == "moved")
        .unwrap();
    let after = emitted[payday_index + 1..]
        .iter()
        .find(|event| event["type"] == "moved")
        .unwrap();
    assert_eq!(before["tiles"], json!([payday]));
    assert_eq!(after["tiles"], json!([destination]));
    assert_eq!(response.snapshot.tile_id, Some(destination));
    assert_eq!(emitted[0]["type"], "diceRolled");
    assert_eq!(
        emitted[0]["fromTileId"], from,
        "the final snapshot has already advanced beyond the roll origin"
    );
    assert_eq!(emitted[0]["plannedTiles"], json!([payday, destination]));
}
