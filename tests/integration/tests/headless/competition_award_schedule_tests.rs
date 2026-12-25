use virtual_life_2d::pixels::{ImageBank, PixelCanvas};
// Original award loops submit their last FLC frame before returning. Replay
// the existing domain fixture through its normal migration and public actions;
// this is not a newly captured natural route or a patched award checkpoint.
use super::*;
use std::{path::PathBuf, sync::OnceLock};
use virtual_life_2d::flic;
use virtual_life_app::{
    presentation,
    scene::{SceneContent, SceneFrame, Transparency},
};
use virtual_life_core::{FrameStep, GameEffectKind, GameSession};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn read(path: &str) -> Value {
    serde_json::from_slice(&virtual_life_integration::read(root().join(path)).unwrap()).unwrap()
}
fn manifest() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| read("assets/manifest.json"))
}
fn source(resource: &str) -> Vec<u8> {
    let sha = &manifest()["resources"][resource]["sha256"];
    let object = manifest()["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|object| object["sha256"] == *sha)
        .unwrap();
    virtual_life_integration::read(root().join(object["path"].as_str().unwrap())).unwrap()
}
fn state(app: &App) -> Value {
    serde_json::from_str::<Value>(&saved_state(app)).unwrap()["state"].clone()
}
fn composed(app: &App) -> SceneFrame {
    let host = app.world().resource::<GameHost>();
    presentation::compose(
        &SceneContent {
            manifest: manifest(),
            maps: &host.catalogs["maps"],
            rules: &host.catalogs["rules"],
        },
        &host.snapshot,
        &host.ui,
    )
}
fn session() -> GameSession {
    let catalogs = catalog();
    let mut content = catalogs["maps"].clone();
    for name in ["events", "rules", "questionnaires"] {
        content[name] = catalogs[name].clone();
    }
    GameSession::from_content(content).unwrap()
}
fn imported_competition() -> App {
    let evidence = read("tests/fixtures/browser-competition.json");
    assert_eq!(evidence["formatVersion"], 1);
    assert_eq!(evidence["checksum"], "43874f42bf326374");
    assert_eq!(evidence["state"]["pending"]["state"]["phase"], "menu");
    // Match export_web_scenarios: the old raw domain fixture is encoded by
    // the existing test-support API, which calls the production validator.
    // No input field, RNG, phase, prize or checksum is manually changed.
    let mut migration = session();
    let payload = migration
        .save_test_state(evidence["state"].clone())
        .unwrap();
    let encoded: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(
        encoded["state"], evidence["state"],
        "the exporter preserves the entire source state"
    );
    assert_eq!(
        encoded["state"]["blockers"],
        json!([
            "fortune_records_32_33_37_uninitialized_original_memory",
            "final_bonus_cards_37_and_above_overwrite_original_heap_pointers",
            "original_event_nonadvancing_opcode_zero",
        ])
    );
    let restored = migration.restore_legacy_save(&payload);
    assert!(restored.ok, "{:?}", restored.error);
    let normalized_json = migration.save();
    let normalized: Value = serde_json::from_str(&normalized_json).unwrap();
    // The authenticated production migration removes these three resolved
    // markers. Change only the expected result, never the imported payload.
    let mut expected_state = evidence["state"].clone();
    expected_state["blockers"] = json!([]);
    assert_eq!(
        normalized["state"], expected_state,
        "legacy migration changes only the three retired blockers"
    );
    for key in ["format", "version", "contentHash"] {
        assert_eq!(
            normalized[key], encoded[key],
            "legacy migration retains envelope {key}"
        );
    }
    migration.validate_save(&normalized_json).unwrap();
    let mut app = app();
    event(
        &mut app,
        "loadLegacy",
        json!({
            "payload":payload,"slot":"slot-1","sourceToken":"competition-award-old-domain-fixture"
        }),
    );
    frame(&mut app, 0);
    {
        let mut host = app.world_mut().resource_mut::<GameHost>();
        assert_eq!(host.ui.screen, Screen::Game, "{}", host.notice);
        assert!(host.error.is_none(), "{:?}", host.error);
        host.loading = false; // Only replace the browser's asset I/O boundary.
    }
    assert_eq!(
        state(&app),
        normalized["state"],
        "import the complete normalized fixture unchanged"
    );
    assert_eq!(
        saved_state(&app),
        normalized_json,
        "public import matches the authenticated migration, including its recomputed checksum"
    );
    app
}
fn command(app: &mut App, action: &str, index: Option<usize>) {
    let mut value = json!({"type":"competitionAction","action":action});
    if let Some(index) = index {
        value["index"] = json!(index);
    }
    input(app, value);
    frame(app, 0);
    let host = app.world().resource::<GameHost>();
    assert!(host.error.is_none(), "{:?}", host.error);
    assert!(
        host.ui.profile["_nativeError"].is_null(),
        "{:?}",
        host.ui.profile["_nativeError"]
    );
}
fn submit_frame(app: &mut App, submission: u32) {
    // The headless schedule omits prepare_scene. Route the queued draw through
    // the real renderer before submitting another quiz command or tick.
    let scene = composed(app);
    assert_eq!(scene.submission, Some(submission));
    load_frame_resources(&mut app.world_mut().resource_mut::<AssetStore>(), &scene);
    app.world_mut().resource_mut::<CurrentScene>().0 = scene;
    frame(app, 0);
    app.world_mut().resource_mut::<CurrentScene>().0 = SceneFrame::default();
}

fn reach_rank(correct_count: usize) -> App {
    let mut app = imported_competition();
    command(&mut app, "choose", Some(2));
    command(&mut app, "continue", None);
    submit_frame(&mut app, 0x0044b9dd);
    for answered in 0..10 {
        let snapshot = app.world().resource::<GameHost>().snapshot.clone();
        assert_eq!(snapshot["pending"]["state"]["phase"], "quizQuestion");
        let correct = snapshot["pending"]["state"]["exam"]["correct"]
            .as_u64()
            .unwrap() as usize;
        command(
            &mut app,
            "answer",
            Some(if answered < correct_count {
                correct
            } else {
                (correct + 1) % 4
            }),
        );
        submit_frame(&mut app, 0x0044b9dd);
        for _ in 0..12 {
            if app.world().resource::<GameHost>().snapshot["pending"]["state"]["phase"]
                != "quizFeedback"
            {
                break;
            }
            frame(&mut app, 143);
            if presentation::sequence_active(&app.world().resource::<GameHost>().ui) {
                submit_frame(&mut app, 0x0044b9dd);
            }
        }
    }
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["pending"]["state"]["phase"],
        "quizResult"
    );
    command(&mut app, "continue", None);
    submit_frame(&mut app, 0x0044b9dd);
    submit_frame(&mut app, 0x0044c439);
    submit_frame(&mut app, 0x0044c46c);
    assert!(!presentation::sequence_active(
        &app.world().resource::<GameHost>().ui
    ));
    assert_eq!(
        app.world().resource::<GameHost>().snapshot["pending"]["state"]["phase"],
        "rankPrize"
    );
    app
}
fn advance_to(app: &mut App, phase: &str, target: u32) {
    for _ in 0..100 {
        let snapshot = &app.world().resource::<GameHost>().snapshot;
        assert_eq!(snapshot["pending"]["state"]["phase"], phase);
        if snapshot["pending"]["state"]["animation"]["frame"] == target {
            return;
        }
        frame(app, 72);
    }
    panic!("did not reach original {phase} frame {target}");
}
fn native_submit_order(rank: bool) {
    // The permanent VS-disassembly evidence includes a PE-byte cross-check.
    // CI needs neither the original executable nor a local audit output file.
    let evidence = read("tests/fixtures/original-competition-lifecycle.json");
    assert_eq!(
        evidence["source"]["sha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    let rows = evidence["awardSubmission"][if rank { "rank" } else { "money" }]
        .as_array()
        .unwrap();
    let expected = if rank {
        [
            ("0044C5A0", "3bc2"),
            ("0044C5A2", "7c05"),
            ("0044C5A4", "be01000000"),
            ("0044C5B2", "e899bf0000"),
            ("0044C5BD", "e85ea60000"),
            ("0044C5C2", "3bf3"),
        ]
    } else {
        [
            ("0044C79C", "3bc2"),
            ("0044C79E", "7c05"),
            ("0044C7A0", "be01000000"),
            ("0044C7AE", "e89dbd0000"),
            ("0044C7B9", "e862a40000"),
            ("0044C7BE", "3bf3"),
        ]
    };
    let mut positions = Vec::new();
    for (address, bytes) in expected {
        let index = rows
            .iter()
            .position(|row| row["address"] == address)
            .unwrap();
        assert_eq!(
            rows[index]["bytes"], bytes,
            "original instruction {address}"
        );
        positions.push(index);
    }
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "last-frame compare sets an exit flag, then draw and Flip still occur before the loop exits"
    );
}
fn reference_tick(app: &App) -> (String, Vec<GameEffectKind>) {
    let mut reference = session();
    assert!(reference.restore(&saved_state(app)).ok);
    let response = reference.frame(FrameStep { elapsed_ms: 72 });
    assert!(response.ok, "{:?}", response.error);
    (
        reference.save(),
        response
            .events
            .into_iter()
            .map(|event| event.kind)
            .collect(),
    )
}
fn main_draw(frame: &SceneFrame, resource: &str, number: u32, x: i32, y: i32) -> bool {
    frame.sprites.iter().any(|sprite| {
        sprite.id == "competition-main"
            && sprite.resource_id == resource
            && sprite.frame == number
            && sprite.x == x
            && sprite.y == y
            && sprite.transparent == Transparency::Index(1)
    })
}
fn load_frame_resources(bank: &mut AssetStore, frame: &SceneFrame) {
    for resource in frame
        .palette
        .iter()
        .chain(frame.palette_sections.iter().map(|entry| &entry.0))
        .chain(
            frame
                .palette_overrides
                .iter()
                .map(|entry| &entry.resource_id),
        )
        .chain(frame.sprites.iter().map(|sprite| &sprite.resource_id))
        .chain(
            frame
                .sprites
                .iter()
                .filter_map(|sprite| sprite.palette.as_ref()),
        )
        .chain(
            frame
                .sprites
                .iter()
                .flat_map(|sprite| sprite.palette_sections.iter().map(|entry| &entry.0)),
        )
    {
        if !bank.has(resource) {
            bank.insert(resource.clone(), source(resource));
        }
    }
}

fn render(frame: &SceneFrame) -> Vec<u8> {
    let mut bank = AssetStore::default();
    load_frame_resources(&mut bank, frame);
    let mut canvas = PixelCanvas::default();
    let mut cache = ImageBank::default();
    for (key, bytes) in bank.changes() {
        cache.insert(key, bytes.unwrap().to_vec());
    }
    canvas.compose(frame, &mut cache);
    assert!(cache.failures.is_empty(), "{:?}", cache.failures);
    assert!(bank.failures.is_empty(), "{:?}", bank.failures);
    canvas.rgba
}

#[test]
fn competition_rank_last_submit_precedes_prize_payment_for_all_three_places() {
    native_submit_order(true);
    let mut failures = Vec::new();
    for (correct, place, prize, resource, last) in [
        (7, 1, 3000, "install/harvest/no_3.flc", 45),
        (8, 2, 6000, "install/harvest/no_2.flc", 45),
        (10, 3, 10000, "install/harvest/no_1.flc", 44),
    ] {
        let original = source(resource);
        assert_eq!(
            u16::from_le_bytes(original[6..8].try_into().unwrap()),
            last as u16 + 1
        );
        let mut app = reach_rank(correct);
        let initial = state(&app);
        assert_eq!(
            initial["pending"]["state"]["animation"]["lastTick"],
            initial["pending"]["state"]["clockMs"]
        );
        frame(&mut app, 71);
        assert_eq!(state(&app)["pending"]["state"]["animation"]["frame"], 0);
        frame(&mut app, 1);
        assert_eq!(state(&app)["pending"]["state"]["animation"]["frame"], 1);
        advance_to(&mut app, "rankPrize", last - 1);
        let before = state(&app);
        assert_eq!(before["pending"]["state"]["place"], place);
        assert_eq!(before["pending"]["state"]["prize"], prize);
        assert_eq!(before["pending"]["state"]["prizePaid"], false);
        let sound_before = composed(&app)
            .sounds
            .into_iter()
            .find(|sound| sound.id == "competition-phase-sound")
            .unwrap();
        let (expected, events) = reference_tick(&app);
        assert_eq!(events, [GameEffectKind::CompetitionAwardFrame]);
        frame(&mut app, 72);
        let unpaid = state(&app);
        assert_eq!(saved_state(&app), expected);
        assert_eq!(unpaid["pending"]["state"]["phase"], "rankPrize");
        assert_eq!(unpaid["pending"]["state"]["prizePaid"], false);
        assert_eq!(unpaid["stats"]["money"], before["stats"]["money"]);
        let terminal = composed(&app);
        if !main_draw(&terminal, resource, last, 183, 87) {
            failures.push(format!("place {place}: domain entered MoneyPrize before the original last rank frame was submitted"));
            continue;
        }
        assert!(terminal.controls.is_empty() && terminal.tick.is_none());
        assert!(
            !terminal
                .sprites
                .iter()
                .any(|sprite| sprite.id == "competition-background"
                    || sprite.resource_id == "install/harvest/feng_mon.flc")
        );
        let sound = terminal
            .sounds
            .iter()
            .find(|sound| sound.id == "competition-phase-sound")
            .unwrap();
        assert_eq!(
            (&sound.resource_id, sound.restart_serial),
            (&sound_before.resource_id, sound_before.restart_serial),
            "retaining the rank submit must not restart its sound"
        );
        submit_frame(&mut app, 0x0044c5bd);
        assert_eq!(saved_state(&app), expected);
        frame(&mut app, 0);
        let settled = state(&app);
        assert_eq!(settled["pending"]["state"]["phase"], "moneyPrize");
        assert_eq!(settled["pending"]["state"]["prizePaid"], true);
        assert_eq!(
            settled["stats"]["money"].as_i64().unwrap(),
            before["stats"]["money"].as_i64().unwrap() + prize
        );
        assert_eq!(settled["rng"], before["rng"]);
        assert_eq!(
            settled["pending"]["state"]["clockMs"],
            unpaid["pending"]["state"]["clockMs"]
        );
        assert!(main_draw(
            &composed(&app),
            "install/harvest/feng_mon.flc",
            0,
            136,
            0
        ));
        frame(&mut app, 71);
        assert_eq!(state(&app)["pending"]["state"]["animation"]["frame"], 0);
        frame(&mut app, 1);
        assert_eq!(state(&app)["pending"]["state"]["animation"]["frame"], 1);
        assert_eq!(state(&app)["stats"]["money"], settled["stats"]["money"]);
    }
    assert!(
        failures.is_empty(),
        "missing original rank submissions: {failures:?}"
    );
}

#[test]
fn competition_money_transparent_last_submit_survives_domain_completion() {
    native_submit_order(false);
    let resource = "install/harvest/feng_mon.flc";
    let mut media = flic::Decoder::new(&source(resource)).unwrap();
    assert_eq!(
        (media.width, media.height, media.frame_count),
        (350, 350, 69)
    );
    let mut penultimate_indices = Vec::new();
    for index in 0..69 {
        media.next_frame().unwrap();
        if index == 67 {
            penultimate_indices = media.indices();
        }
    }
    assert!(
        media.indices().iter().all(|&index| index == 1),
        "original frame 68 is fully transparent key 1"
    );
    assert_eq!(
        penultimate_indices
            .iter()
            .filter(|&&index| index != 1)
            .count(),
        208
    );
    let mut app = reach_rank(10);
    for _ in 0..100 {
        if app.world().resource::<GameHost>().snapshot["pending"]["state"]["phase"] == "moneyPrize"
        {
            break;
        }
        frame(&mut app, 72);
        if composed(&app).submission == Some(0x0044c5bd) {
            submit_frame(&mut app, 0x0044c5bd);
            frame(&mut app, 0);
        }
    }
    // A repaired rank endpoint may still own the last displayed submit.
    // Consume it through the normal schedule, never clear the queue by hand.
    for _ in 0..2 {
        if !presentation::sequence_active(&app.world().resource::<GameHost>().ui) {
            break;
        }
        frame(&mut app, 1);
    }
    advance_to(&mut app, "moneyPrize", 67);
    let before = state(&app);
    let prior = composed(&app);
    assert!(main_draw(&prior, resource, 67, 136, 0));
    let (expected, events) = reference_tick(&app);
    assert_eq!(
        events
            .iter()
            .filter(|kind| **kind == GameEffectKind::CompetitionCompleted)
            .count(),
        1
    );
    assert!(!events.contains(&GameEffectKind::CompetitionPrize));
    frame(&mut app, 72);
    let settled = state(&app);
    assert_eq!(
        saved_state(&app),
        expected,
        "completion and any following turn work keep their original domain timing"
    );
    assert_eq!(settled["phase"], "playing");
    assert!(settled["hostActivity"].is_null() && settled["pending"].is_null());
    assert_eq!(settled["stats"]["money"], before["stats"]["money"]);
    assert_eq!(settled["rng"], before["rng"]);
    let terminal = composed(&app);
    assert!(
        main_draw(&terminal, resource, 68, 136, 0),
        "completion discarded the original transparent money frame before its final submit"
    );
    assert!(terminal.controls.is_empty() && terminal.tick.is_none());
    assert!(
        terminal
            .sprites
            .iter()
            .any(|sprite| sprite.id == "competition-background"
                && sprite.resource_id == "install/harvest/bg01.bmp"
                && (sprite.x, sprite.y) == (0, 0))
    );
    assert!(
        terminal
            .sprites
            .iter()
            .any(|sprite| sprite.id == "competition-opening"
                && sprite.resource_id == "install/harvest/feng_ani.flc"
                && sprite.frame == 42
                && (sprite.x, sprite.y) == (120, 62))
    );
    let sound_before = prior
        .sounds
        .iter()
        .find(|sound| sound.id == "competition-phase-sound")
        .unwrap();
    let sound_after = terminal
        .sounds
        .iter()
        .find(|sound| sound.id == "competition-phase-sound")
        .unwrap();
    assert_eq!(
        (&sound_after.resource_id, sound_after.restart_serial),
        (&sound_before.resource_id, sound_before.restart_serial)
    );
    let old_pixels = render(&prior);
    let final_pixels = render(&terminal);
    let mut backdrop = terminal.clone();
    backdrop
        .sprites
        .retain(|sprite| sprite.id != "competition-main");
    assert_eq!(
        final_pixels,
        render(&backdrop),
        "transparent frame 68 must expose the retained competition background and opening frame"
    );
    let differences: Vec<_> = old_pixels
        .chunks_exact(4)
        .zip(final_pixels.chunks_exact(4))
        .enumerate()
        .filter_map(|(index, (old, new))| (old != new).then_some(index))
        .collect();
    assert_eq!(
        differences.len(),
        208,
        "the original 208 visible money pixels disappear on their own final submit"
    );
    assert!(
        differences
            .iter()
            .all(|&index| (346..=370).contains(&(index % 640))
                && (257..=275).contains(&(index / 640)))
    );
    let completed = saved_state(&app);
    frame(&mut app, 1);
    assert_eq!(
        saved_state(&app),
        completed,
        "the display handoff must not complete or pay again"
    );
    assert!(
        !composed(&app)
            .sprites
            .iter()
            .any(|sprite| sprite.id.starts_with("competition-"))
    );
}
