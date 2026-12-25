//! Reproduce controlled final-battle ending entrypoints through GameSession.
//!
//! These are not natural full-life captures. Only the initial final-battle
//! game and RNG are grafted onto the existing validated owner state. Every
//! later action and tick runs through production commands; native `after`
//! rows are comparison-only and are never assigned to the session.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
use virtual_life_core::{
    GameCommand, GameEffectKind, GameSession,
    final_battle::{FinalBattleGame, FinalBattleInput, FinalBattlePhase, FinalBattleRules},
    rng::ReplayRng,
};

const SOURCE: &str = "tests/fixtures/browser-final-combat.json";
const SOURCE_SHA: &str = "cf5a7bc30e49fb1a1cba53e77eff96470ddd8c06bf262fc74ebbe577588d9da3";
const NATIVE: &str = "tests/fixtures/original-final-battle.json";
const NATIVE_SHA: &str = "e4c49853d59bc36b674a027fec3c595e0be2e425530f7dfc317cfd16a104b8ee";
const ORIGINAL_SHA: &str = "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0";
const OUTPUT: &str = "tests/fixtures/final-ending-entrypoints.json";
const SAVED_AT: &str = "2026-11-17T00:00:00.000Z";
const WARMUP_FRAMES: usize = 8;

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn read(root: &Path, path: &str) -> Result<(Vec<u8>, Value), String> {
    let bytes = virtual_life_integration::read(root.join(path))
        .map_err(|error| format!("{path}: {error}"))?;
    let value = serde_json::from_slice(&bytes).map_err(|error| format!("{path}: {error}"))?;
    Ok((bytes, value))
}

fn require(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn state(session: &GameSession) -> Result<Value, String> {
    let value: Value = serde_json::from_str(&session.save()).map_err(|error| error.to_string())?;
    Ok(value["state"].clone())
}

fn normalized_owner(content: &Value, original: &Value) -> Result<(GameSession, String), String> {
    require(
        original["hostActivity"]["kind"] == "finalBattle",
        "Source owner is not finalBattle",
    )?;
    require(
        original["pending"]["game"] == "final",
        "Source pending game is not final",
    )?;
    require(
        original["pending"]["state"]["clockMs"] == 7819,
        "Source final entry changed",
    )?;
    require(
        original["vm"].is_null(),
        "Source unexpectedly has an active VM",
    )?;
    let labels = json!([
        "fortune_records_32_33_37_uninitialized_original_memory",
        "final_bonus_cards_37_and_above_overwrite_original_heap_pointers",
        "original_event_nonadvancing_opcode_zero",
    ]);
    require(
        original["blockers"] == labels,
        "Source legacy blocker labels changed",
    )?;
    let mut session = GameSession::from_content(content.clone())?;
    let encoded = session.save_test_state(original.clone())?;
    require(
        state(&session)? == *original,
        "save_test_state unexpectedly rewrote source state",
    )?;
    let restored = session.restore_legacy_save(&encoded);
    require(
        restored.ok,
        format!("Legacy normalization failed: {:?}", restored.error),
    )?;
    let mut normalized = original.clone();
    normalized["blockers"] = json!([]);
    require(
        state(&session)? == normalized,
        "Legacy normalization changed more than the three repaired labels",
    )?;
    Ok((session, encoded))
}

fn initial_game(row: &Value, rules: &FinalBattleRules) -> Result<FinalBattleGame, String> {
    let mut game = FinalBattleGame::new(
        FinalBattleInput {
            sex: 0,
            career: -1,
            life_level: 1,
            equipped_count: 0,
            valuation: [0; 14],
        },
        rules,
    )?;
    // The original isolated combat harness enters Playing at this baseline.
    // These documented inputs precede all replay; no expected output is used.
    game.phase = FinalBattlePhase::Playing;
    game.hp = 30000;
    game.displayed_hp = 30000;
    game.power = 20;
    let mut value = serde_json::to_value(game).map_err(|error| error.to_string())?;
    for (key, initial) in row["initial"]
        .as_object()
        .ok_or("Native initial inputs missing")?
    {
        require(
            matches!(key.as_str(), "hp" | "displayedHp" | "power"),
            format!("Unexpected native initial field {key}"),
        )?;
        value[key] = initial.clone();
    }
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn compare_native(
    game: &Value,
    rng: &Value,
    input: &Value,
    sequence: usize,
    frame: usize,
) -> Result<usize, String> {
    let expected = input["after"]
        .as_object()
        .ok_or("Native after record missing")?;
    for (field, value) in expected {
        let actual = match field.as_str() {
            "rngState" => &rng["state"],
            "rngDraws" => &rng["draws"],
            _ => &game[field],
        };
        require(
            actual == value,
            format!(
                "Native sequence {sequence} frame {frame} field {field}: actual {actual}, expected {value}"
            ),
        )?;
    }
    Ok(expected.len())
}

fn send(
    session: &mut GameSession,
    command: GameCommand,
    frame: usize,
    commands: &mut Vec<Value>,
) -> Result<(), String> {
    let sequence = session
        .snapshot()
        .last_seq
        .checked_add(1)
        .ok_or("Command sequence exhausted")?;
    let mut recorded = serde_json::to_value(&command).map_err(|error| error.to_string())?;
    recorded["seq"] = json!(sequence);
    let response = session.send(command);
    require(
        response.ok,
        format!(
            "Native frame {frame}, command {recorded}: {:?}",
            response.error
        ),
    )?;
    require(
        session.snapshot().last_seq == sequence,
        "send did not assign the recorded sequence",
    )?;
    commands.push(json!({"nativeFrameIndex":frame,"command":recorded}));
    Ok(())
}

fn checkpoint(
    session: &mut GameSession,
    native_frame_index: usize,
    prefix_length: usize,
) -> Result<Value, String> {
    let payload = session.save();
    let restored = session.restore(&payload);
    require(
        restored.ok,
        format!("Checkpoint restore failed: {:?}", restored.error),
    )?;
    require(
        session.save() == payload,
        "Checkpoint is not canonically stable on restore",
    )?;
    let current = state(session)?;
    let envelope = json!({
        "format":"virtual-life-bevy-save", "version":1, "savedAt":SAVED_AT,
        "contentId":session.content_identity(), "payload":payload,
        "checksum":sha256(payload.as_bytes()),
    });
    let envelope_text =
        serde_json::to_string_pretty(&envelope).map_err(|error| error.to_string())?;
    Ok(json!({
        "nativeFrameIndex":native_frame_index, "commandPrefixLength":prefix_length,
        "payload":payload, "sha256":sha256(payload.as_bytes()),
        "envelope":envelope, "envelopeText":envelope_text,
        "envelopeSha256":sha256(envelope_text.as_bytes()),
        "gameSha256":sha256(&serde_json::to_vec(&current["hostActivity"]["game"]).map_err(|error|error.to_string())?),
        "rng":current["rng"], "clockMs":current["hostActivity"]["game"]["clockMs"],
        "lastSeq":current["lastSeq"], "revision":current["revision"],
    }))
}

fn export_case(
    content: &Value,
    source: &Value,
    native: &Value,
    sequence: usize,
) -> Result<Value, String> {
    let id = if sequence == 2 { "loss" } else { "win" };
    let row = &native["sequences"][sequence];
    let frames = row["frames"].as_array().ok_or("Native frames missing")?;
    require(
        frames.len() == if sequence == 2 { 273 } else { 1260 },
        "Native sequence length changed",
    )?;
    let seed = row["seed"].as_u64().ok_or("Native seed missing")?;
    require(
        seed == if sequence == 2 { 1999 } else { 42 },
        "Native sequence seed changed",
    )?;
    let rules: FinalBattleRules = serde_json::from_value(content["rules"]["finalBattle"].clone())
        .map_err(|error| error.to_string())?;
    let game = initial_game(row, &rules)?;
    let rng = ReplayRng::new(seed);
    let (mut session, source_encoded) = normalized_owner(content, &source["state"])?;
    let normalized_payload = session.save();
    let original = state(&session)?;
    let mut controlled = original.clone();
    controlled["hostActivity"]["game"] = json!(game);
    controlled["pending"]["state"] = json!(game);
    controlled["rng"] = json!(rng);
    let mut restored_leaves = controlled.clone();
    restored_leaves["hostActivity"]["game"] = original["hostActivity"]["game"].clone();
    restored_leaves["pending"]["state"] = original["pending"]["state"].clone();
    restored_leaves["rng"] = original["rng"].clone();
    require(
        restored_leaves == original,
        "Initial graft changed a field outside its three-leaf whitelist",
    )?;
    let initial_payload = session.save_test_state(controlled.clone())?;
    require(
        state(&session)? == controlled,
        "Normal restore validation rewrote the controlled initial state",
    )?;

    let mut commands = Vec::new();
    let mut checked_fields = 0;
    let mut checks = Vec::new();
    let mut browser_entry = None;
    // Browser setup can replay eight genuine native ticks so its presentation
    // clocks and actual previous front are established before the terminal.
    let browser_prefix_frames = frames.len() - 1 - WARMUP_FRAMES;
    for (frame, input) in frames.iter().take(frames.len() - 1).enumerate() {
        if let Some(action) = input["action"].as_str() {
            send(
                &mut session,
                GameCommand::BattleAction {
                    seq: 0,
                    action: action.into(),
                    index: input["index"].as_u64().map(|value| value as usize),
                },
                frame,
                &mut commands,
            )?;
        }
        let elapsed = input["elapsedMs"]
            .as_u64()
            .ok_or("Native elapsedMs missing")?;
        let elapsed_ms = u32::try_from(elapsed).map_err(|_| "Native elapsedMs overflows u32")?;
        send(
            &mut session,
            GameCommand::BattleTick {
                seq: 0,
                elapsed_ms,
                pointer: None,
            },
            frame,
            &mut commands,
        )?;
        let current = state(&session)?;
        require(
            current["hostActivity"]["kind"] == "finalBattle",
            format!("Sequence {sequence} ended at nonterminal frame {frame}"),
        )?;
        require(
            current["pending"]["state"] == current["hostActivity"]["game"],
            "Pending/host final game mismatch",
        )?;
        require(
            current["hostActivity"]["game"]["finished"] == false,
            "Prefix already finished",
        )?;
        checked_fields += compare_native(
            &current["hostActivity"]["game"],
            &current["rng"],
            input,
            sequence,
            frame,
        )?;
        checks.push(json!({"nativeFrameIndex":frame,
            "afterSha256":sha256(&serde_json::to_vec(&input["after"]).map_err(|error| error.to_string())?),
            "gameSha256":sha256(&serde_json::to_vec(&current["hostActivity"]["game"]).map_err(|error| error.to_string())?),
            "rng":current["rng"]}));
        if frame + 1 == browser_prefix_frames {
            browser_entry = Some(checkpoint(&mut session, frame, commands.len())?);
        }
    }
    let penultimate = checkpoint(&mut session, frames.len() - 2, commands.len())?;
    let before = state(&session)?;
    let terminal_input = frames.last().ok_or("Empty native sequence")?;
    require(
        terminal_input["action"].is_null() && terminal_input["elapsedMs"] == 17,
        "Terminal input must be an action-free 17ms tick",
    )?;
    let mut terminal_game: FinalBattleGame =
        serde_json::from_value(before["hostActivity"]["game"].clone())
            .map_err(|error| error.to_string())?;
    let mut terminal_rng: ReplayRng =
        serde_json::from_value(before["rng"].clone()).map_err(|error| error.to_string())?;
    terminal_game.tick(17, &rules, &mut terminal_rng)?;
    checked_fields += compare_native(
        &json!(terminal_game),
        &json!(terminal_rng),
        terminal_input,
        sequence,
        frames.len() - 1,
    )?;
    require(
        terminal_game.finished,
        "Actual terminal tick did not finish",
    )?;
    require(
        json!(terminal_rng) == before["rng"],
        "Terminal tick unexpectedly drew RNG",
    )?;
    require(
        (terminal_game.hp, terminal_game.enemy_hp)
            == if sequence == 2 {
                (0, 29970)
            } else {
                (53670, 0)
            },
        "Terminal native outcome changed",
    )?;
    let terminal_seq = session
        .snapshot()
        .last_seq
        .checked_add(1)
        .ok_or("Terminal sequence exhausted")?;
    let response = session.send(GameCommand::BattleTick {
        seq: 0,
        elapsed_ms: 17,
        pointer: None,
    });
    require(
        response.ok,
        format!("Terminal GameSession tick failed: {:?}", response.error),
    )?;
    require(
        response
            .events
            .iter()
            .filter(|event| event.kind == GameEffectKind::LifeCompleted)
            .count()
            == 1,
        "Terminal tick must complete life exactly once",
    )?;
    let expected_domain_payload = session.save();
    let after = state(&session)?;
    require(
        after["hostActivity"]["kind"] == "ending" && after["pending"]["kind"] == "ending",
        "GameSession did not immediately hand off to Ending",
    )?;
    require(
        after["rng"] == before["rng"],
        "Ending handoff unexpectedly drew RNG",
    )?;
    let restored = session.restore(&expected_domain_payload);
    require(
        restored.ok && session.save() == expected_domain_payload,
        "Terminal domain reference is not stable on restore",
    )?;
    let mut browser_entry = browser_entry.ok_or("Browser warmup checkpoint not captured")?;
    let warmup = &frames[browser_prefix_frames..frames.len() - 1];
    require(
        warmup
            .iter()
            .all(|frame| frame["action"].is_null() && frame["elapsedMs"] == 17),
        "Browser warmup must contain exactly eight action-free 17ms ticks",
    )?;
    browser_entry["warmupFrames"] = json!(warmup.iter().enumerate().map(|(offset,input)|json!({
        "nativeFrameIndex":browser_prefix_frames+offset,"elapsedMs":input["elapsedMs"],"after":input["after"],
    })).collect::<Vec<_>>());
    eprintln!(
        "verified controlled {id}: {} prefix frames, {} commands, {checked_fields} native fields including terminal",
        frames.len() - 1,
        commands.len()
    );
    Ok(json!({
        "id":id, "nativeSequence":sequence, "nativeFrameCount":frames.len(),
        "provenance":"controlled initial final-battle inputs attached to a validated legacy owner; production GameSession command replay; not a natural full-life route",
        "sourceEncodedPayload":source_encoded,
        "normalizedOwnerPayload":normalized_payload,
        "initialInput":{"constructor":{"sex":0,"career":-1,"lifeLevel":1,"equippedCount":0,"valuation":[0,0,0,0,0,0,0,0,0,0,0,0,0,0]},
            "harnessBaseline":{"phase":"playing","hp":30000,"displayedHp":30000,"power":20},"nativeOverrides":row["initial"],"seed":seed},
        "initialGraftPaths":["/hostActivity/game","/pending/state","/rng"],
        "initialPayload":initial_payload,"initialSha256":sha256(initial_payload.as_bytes()),
        "commands":commands,"verifiedNativeFields":checked_fields,"frameChecks":checks,
        "browserEntry":browser_entry,"penultimate":penultimate,
        "terminal":{"nativeFrameIndex":frames.len()-1,"nativeInput":{"elapsedMs":17},
            "command":{"type":"battleTick","seq":terminal_seq,"elapsedMs":17},
            "nativeAfter":terminal_input["after"],"game":terminal_game,"rng":terminal_rng,
            "expectedDomainPayload":expected_domain_payload,"expectedDomainSha256":sha256(expected_domain_payload.as_bytes()),
            "domainReferenceScope":"production GameSession terminal tick from this exact checkpoint; comparison reference, not independently observed native whole-domain bytes"},
    }))
}

fn run() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let arguments: Vec<_> = env::args().skip(1).collect();
    require(
        arguments.is_empty() || (arguments.len() == 1 && arguments[0] == "--check"),
        "Usage: export_final_ending_entrypoints [--check]",
    )?;
    let check = !arguments.is_empty();
    let (source_bytes, source) = read(&root, SOURCE)?;
    let (native_bytes, native) = read(&root, NATIVE)?;
    require(
        sha256(&source_bytes) == SOURCE_SHA,
        "Frozen source fixture hash changed",
    )?;
    require(
        sha256(&native_bytes) == NATIVE_SHA,
        "Frozen native vector hash changed",
    )?;
    require(
        native["sourceSha256"] == ORIGINAL_SHA,
        "Native vector original EXE hash changed",
    )?;
    let (map_bytes, mut content) = read(&root, "assets/catalog/maps.json")?;
    let mut catalogs = vec![json!({"path":"assets/catalog/maps.json","sha256":sha256(&map_bytes)})];
    for name in ["events", "rules", "questionnaires"] {
        let path = format!("assets/catalog/{name}.json");
        let (bytes, value) = read(&root, &path)?;
        catalogs.push(json!({"path":path,"sha256":sha256(&bytes)}));
        content[name] = value;
    }
    let loss = export_case(&content, &source, &native, 2)?;
    let win = export_case(&content, &source, &native, 3)?;
    for (path, expected) in [(SOURCE, SOURCE_SHA), (NATIVE, NATIVE_SHA)] {
        let bytes = virtual_life_integration::read(root.join(path))
            .map_err(|error| format!("{path}: {error}"))?;
        require(
            sha256(&bytes) == expected,
            format!("Source changed during replay: {path}"),
        )?;
    }
    for catalog in &catalogs {
        let path = catalog["path"].as_str().ok_or("Catalog path missing")?;
        let bytes = virtual_life_integration::read(root.join(path))
            .map_err(|error| format!("{path}: {error}"))?;
        require(
            json!(sha256(&bytes)) == catalog["sha256"],
            format!("Catalog changed during replay: {path}"),
        )?;
    }
    let result = json!({
        "formatVersion":1,
        "description":"Controlled final-battle terminal entrypoints replayed through production GameSession commands; no after-state, finished flag, animation frame or RNG-result injection",
        "generator":"crates/virtual-life-core/examples/export_final_ending_entrypoints.rs",
        "source":{"path":SOURCE,"sha256":SOURCE_SHA,"rawText":String::from_utf8(source_bytes).map_err(|error|error.to_string())?},
        "native":{"path":NATIVE,"sha256":NATIVE_SHA,"sourceExeSha256":ORIGINAL_SHA},
        "catalogs":catalogs,"cases":{"loss":loss,"win":win},
    });
    let mut bytes = serde_json::to_vec_pretty(&result).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    let path = root.join(OUTPUT);
    if check {
        let existing = virtual_life_integration::read(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        require(
            existing == bytes,
            "Final-ending fixture differs from complete checked command replay",
        )?;
        eprintln!(
            "verified {OUTPUT}: {} bytes, SHA-256 {}",
            bytes.len(),
            sha256(&bytes)
        );
    } else {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                format!(
                    "{}: {error}; existing evidence is never overwritten",
                    path.display()
                )
            })?;
        file.write_all(&bytes).map_err(|error| error.to_string())?;
        eprintln!(
            "created {OUTPUT}: {} bytes, SHA-256 {}",
            bytes.len(),
            sha256(&bytes)
        );
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("final-ending entrypoint export failed: {error}");
        std::process::exit(1);
    }
}
