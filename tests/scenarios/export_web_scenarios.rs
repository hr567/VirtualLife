//! Re-encode checked-in domain evidence for real browser file-import tests.
//! Requires test-support and is never linked into the production WASM client.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};
use virtual_life_core::{GameCommand, GameSession, Profile};

const SAVED_AT: &str = "2026-10-29T00:00:00.000Z";
fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
fn read(path: &Path) -> Result<Value, String> {
    serde_json::from_str(
        &virtual_life_integration::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?,
    )
    .map_err(|error| format!("{}: {error}", path.display()))
}
fn write_scenario(
    directory: &Path,
    id: &str,
    session: &mut GameSession,
    payload: String,
    source: &str,
    source_hash: Option<String>,
) -> Result<Value, String> {
    let verified = session.restore(&payload);
    if !verified.ok {
        return Err(format!("{id}: fresh restore failed: {:?}", verified.error));
    }
    if session.save() != payload {
        return Err(format!("{id}: fresh save is not canonically stable"));
    }
    let envelope = json!({"format":"virtual-life-bevy-save","version":1,"savedAt":SAVED_AT,"contentId":session.content_identity(),"payload":payload,"checksum":sha256(payload.as_bytes())});
    let file = format!("{id}.json");
    fs::write(
        directory.join(&file),
        serde_json::to_vec_pretty(&envelope).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let snapshot = session.snapshot();
    let pending = snapshot.pending.as_ref().unwrap_or(&Value::Null);
    let summary = json!({"id":id,"file":file,"source":source,"sourceSha256":source_hash,"contentId":session.content_identity(),"phase":snapshot.phase,"mapId":snapshot.map_id,"pendingKind":pending["kind"],"game":pending["game"],"nativeKind":snapshot.native_view.as_ref().map(|view|&view["kind"]),"statePhase":pending["state"]["phase"],"lastSeq":snapshot.last_seq,"turn":snapshot.turn});
    eprintln!(
        "exported {id}: phase={} kind={} game={}",
        snapshot.phase, pending["kind"], pending["game"]
    );
    Ok(summary)
}
// Adapt the frame boundaries of the two historical public recordings. Only
// timing changes: keep the ordered player inputs, total time and command IDs.
fn replay_inputs(recorded: &[Value]) -> Result<Vec<Value>, String> {
    let mut inputs = recorded.to_vec();
    for (i, command) in recorded.iter().enumerate() {
        // At seq 11516 the losing summary has waited 71 ms on shake 13.
        // Finish the three 100 ms waits and retain the final flip. Split
        // the same 4 * 71 ms without inserting a command or skipping input.
        if let Some(seq @ 11517..=11520) = command["seq"].as_u64() {
            if command["type"] != "minigameTick" || command["elapsedMs"] != 71 {
                return Err(format!("Unexpected tracking summary frame at {seq}"));
            }
            inputs[i]["elapsedMs"] = json!([29, 100, 100, 55][(seq - 11517) as usize]);
        }
        // On round three the final actor still has two pixels to settle.
        // Finish that movement before sending the original choice.
        if command["seq"] == 11416 {
            if command["type"] != "minigameAction"
                || command["action"] != "choose"
                || command["index"] != 1
                || !recorded
                    .get(i + 1)
                    .is_some_and(|next| next["type"] == "minigameTick" && next["elapsedMs"] == 71)
            {
                return Err("Unexpected third tracking choice".into());
            }
            inputs.swap(i, i + 1);
            inputs[i]["seq"] = command["seq"].clone();
            inputs[i + 1]["seq"] = recorded[i + 1]["seq"].clone();
        }
        // The original award now submits its terminal frame before returning.
        // Keep the two recorded prize frames but spend their time on the last
        // tick, so the first tick does not already leave the competition.
        if command["type"] == "competitionTick"
            && recorded
                .get(i + 1)
                .is_some_and(|next| next["type"] == "rollDice")
        {
            if i == 0
                || recorded[i - 1]["type"] != "competitionTick"
                || command["elapsedMs"] != 71
                || recorded[i - 1]["elapsedMs"] != 71
            {
                return Err(format!("Unexpected competition exit at command {i}"));
            }
            inputs[i - 1]["elapsedMs"] = json!(0);
            inputs[i]["elapsedMs"] = json!(142);
        }
        // The original reel draws its last spinning frame before accepting
        // the stop. Queue the request before that frame to preserve its RNG.
        if command["type"] != "minigameAction" || command["action"] != "stop" {
            continue;
        }
        if i == 0
            || recorded[i - 1]["type"] != "minigameTick"
            || recorded[i - 1]["elapsedMs"] != 71
            || command["index"] != 0
        {
            return Err(format!("Unexpected reel stop at command {i}"));
        }
        inputs.swap(i - 1, i);
        inputs[i - 1]["seq"] = recorded[i - 1]["seq"].clone();
        inputs[i]["seq"] = command["seq"].clone();
    }
    let elapsed = |commands: &[Value]| {
        commands
            .iter()
            .filter_map(|command| command["elapsedMs"].as_u64())
            .sum::<u64>()
    };
    if elapsed(recorded) != elapsed(&inputs) {
        return Err("Replay changed total recorded time".into());
    }
    Ok(inputs)
}

/// Replay the checked-in public route without modifying the imported save or RNG.
fn export_retained_battle_route(
    root: &Path,
    directory: &Path,
    content: &Value,
) -> Result<Value, String> {
    const SOURCE_SHA256: &str = "7936afca27694d9e7e2c4cacb39ab21e0ddc9d17cfbe3fecaa173eee32f31035";
    const CHECKPOINT_SHA256: &str =
        "fed26e0347f3365aad719bb49ad6a1cf829e6a067b33b7425a4d57eda6a25b76";
    const TARGET_SHA256: &str = "5fb55dda3e6ee48328d0eb0f02fa645fb3a2f031a681043b02b4eaf79b46c217";
    let source = "tests/fixtures/browser-battle-retained-route.json";
    let bytes =
        virtual_life_integration::read(root.join(source)).map_err(|error| error.to_string())?;
    let route: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let original = route["source"]["payload"]
        .as_str()
        .ok_or("Missing original public payload")?;
    if route["source"]["sha256"] != SOURCE_SHA256 || sha256(original.as_bytes()) != SOURCE_SHA256 {
        return Err("Original public BG3 route payload hash differs".into());
    }
    let mut session = GameSession::from_content(content.clone())?;
    let restored = session.restore(original);
    if !restored.ok || session.save() != original {
        return Err(format!(
            "BG3 source must restore without rewriting: {:?}",
            restored.error
        ));
    }
    let commands = route["commands"]
        .as_array()
        .ok_or("Missing public BG3 commands")?;
    let prefix = route["checkpoint"]["commandPrefixLength"]
        .as_u64()
        .ok_or("Missing checkpoint prefix")? as usize;
    if route["formatVersion"] != 1
        || commands.len() != 1004
        || prefix != 942
        || route["checkpoint"]["scenario"] != "battle-retained-before-stop"
        || route["checkpoint"]["sha256"] != CHECKPOINT_SHA256
        || route["target"]["sha256"] != TARGET_SHA256
    {
        return Err("Public BG3 route metadata differs from the observed route".into());
    }
    let mut checkpoint = None;
    for (index, value) in replay_inputs(commands)?.iter().enumerate() {
        if index + 1 == prefix {
            // The browser starts before the click. Capture the original
            // spinning tick independently from the full stop replay.
            let mut paused = GameSession::from_content(content.clone())?;
            let before = session.save();
            if !paused.restore(&before).ok || paused.save() != before {
                return Err("BG3 reel entry is not a stable save".into());
            }
            let frame =
                serde_json::from_value(commands[index].clone()).map_err(|e| e.to_string())?;
            if !paused.dispatch(frame).ok {
                return Err("BG3 spinning frame failed".into());
            }
            let payload = paused.save();
            if sha256(payload.as_bytes()) != CHECKPOINT_SHA256 {
                return Err("Public BG3 checkpoint changed during replay".into());
            }
            checkpoint = Some(payload);
        }
        let command: GameCommand =
            serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
        if matches!(
            command,
            GameCommand::Cheat { .. } | GameCommand::RollDice { value: Some(_), .. }
        ) {
            return Err("The natural BG3 route must not use cheats or forced dice".into());
        }
        if command.seq() != session.snapshot().last_seq + 1 {
            return Err(format!("BG3 command {index}: nonsequential public input"));
        }
        let response = session.dispatch(command);
        if !response.ok {
            return Err(format!("BG3 public command {index}: {:?}", response.error));
        }
    }
    if sha256(session.save().as_bytes()) != TARGET_SHA256 {
        return Err("Natural BG3 target changed during complete public replay".into());
    }
    let snapshot = session.snapshot();
    let state = &snapshot
        .pending
        .as_ref()
        .ok_or("BG3 target has no pending battle")?["state"];
    if snapshot.last_seq != 13335
        || snapshot.turn != 35
        || state["clockMs"] != 27
        || state["phase"] != "intro"
        || state["showOpening"] != false
        || state["help"] != false
        || state["background"] != 3
        || state["playerClass"] != 30
        || state["enemy"] != 1
        || state["input"]["sex"] != 1
        || state["input"]["stage"] != 5
        || state["input"]["career"] != -1
    {
        return Err("Natural BG3 target is not the observed public Intro".into());
    }
    let mut summary = write_scenario(
        directory,
        route["checkpoint"]["scenario"]
            .as_str()
            .ok_or("Missing BG3 scenario name")?,
        &mut session,
        checkpoint.ok_or("BG3 checkpoint was not reached")?,
        source,
        Some(sha256(&bytes)),
    )?;
    summary["publicSourceSha256"] = route["source"]["sha256"].clone();
    summary["publicCommandPrefix"] = json!(prefix);
    summary["publicCommandCount"] = json!(commands.len());
    summary["publicTargetSha256"] = route["target"]["sha256"].clone();
    Ok(summary)
}

fn verify_damage_route_audio(state: &Value, recorded: &Value) -> Result<(), String> {
    for pointer in ["/pending/state", "/hostActivity/game"] {
        let game = state.pointer(pointer).ok_or("Missing damage route game")?;
        for key in ["clockMs", "phase", "sounds", "soundStops"] {
            if game[key] != recorded[key] {
                return Err(format!(
                    "Damage route audio endpoint {}: {pointer}/{key} differs",
                    recorded["seq"]
                ));
            }
        }
        if game["soundSerial"] != recorded["expectedSerial"] {
            return Err(format!(
                "Damage route audio serial differs at {}: {pointer}",
                recorded["seq"]
            ));
        }
    }
    Ok(())
}

fn verify_damage_route_target(
    session: &GameSession,
    recorded: &Value,
    extra_commands: u64,
    expected_sound_serial: &Value,
) -> Result<(), String> {
    let replayed = session.save();
    session
        .validate_save(&replayed)
        .map_err(|error| format!("Replayed damage route save is invalid: {error:?}"))?;
    let mut actual: Value = serde_json::from_str(&replayed).map_err(|error| error.to_string())?;
    let mut expected: Value = serde_json::from_str(recorded["payload"].as_str().unwrap())
        .map_err(|error| error.to_string())?;
    // The discovery predates these additive presentation fields. Check their
    // exact values, then compare every remaining state field and the whole RNG.
    let expected_powers = json!([
        expected["state"]["pending"]["state"]["attackPower"],
        expected["state"]["pending"]["state"]["defensePower"]
    ]);
    for pointer in [
        "/state/pending/state/drawnHud",
        "/state/hostActivity/game/drawnHud",
    ] {
        let hud = actual
            .pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .ok_or("Fresh damage route has no captured HUD")?;
        if hud.remove("damage") != Some(json!([null, 17])) {
            return Err("Damage route: original draw value was not retained".into());
        }
        if expected.pointer(&format!("{pointer}/damage")).is_some() {
            return Err("Historical damage route unexpectedly contains new draw history".into());
        }
        if hud.remove("powers") != Some(expected_powers.clone())
            || expected.pointer(&format!("{pointer}/powers")).is_some()
        {
            return Err("Damage route: unexpected captured power values".into());
        }
    }
    for key in ["lastSeq", "revision"] {
        expected["state"][key] = json!(expected["state"][key].as_u64().unwrap() + extra_commands);
    }
    // The preserved pre-audit28 implementation independently supplies the exact
    // call count. Extend the old expectation; keep the actual serial in the full
    // state comparison so an incorrect or missing serial cannot be normalized away.
    for pointer in ["/state/pending/state", "/state/hostActivity/game"] {
        let game = expected
            .pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .ok_or("Missing recorded damage route game")?;
        if game
            .insert("soundSerial".into(), expected_sound_serial.clone())
            .is_some()
        {
            return Err("Historical damage route unexpectedly contains an audio serial".into());
        }
    }
    // Original checksums are authenticated before replay; the fresh checksum
    // covers the new field and actual extra input. No saved payload is rewritten.
    if actual["state"] != expected["state"]
        || ["format", "version", "contentHash"]
            .iter()
            .any(|key| actual[key] != expected[key])
    {
        return Err("Damage route: gameplay, RNG or existing presentation changed".into());
    }
    Ok(())
}

/// Replay a natural god battle from a new session, retaining the recorded save
/// bytes. Only the explicitly checked draw histories may differ at the impact.
fn export_damage_text_battle_route(
    root: &Path,
    directory: &Path,
    content: &Value,
) -> Result<Value, String> {
    const SOURCE_SHA256: &str = "f1320f0e0eebfc7516bbb7b19e6b6a438eb18583c0c33235f9161f5539d44dbc";
    const CHECKPOINT_SHA256: &str =
        "801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159";
    let source = "tests/fixtures/browser-battle-damage-text-route.json";
    let bytes =
        virtual_life_integration::read(root.join(source)).map_err(|error| error.to_string())?;
    if sha256(&bytes) != "dd07705ebb769f4f9c1dbb0483aa29939cfce115ae6d43db15af62c3382c86fd" {
        return Err("Public damage text route evidence changed".into());
    }
    let route: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let audio_source = "tests/fixtures/browser-battle-damage-audio-calls.json";
    let audio_bytes = virtual_life_integration::read(root.join(audio_source))
        .map_err(|error| error.to_string())?;
    let audio_sha256 = "153e8a8d9c7e9e41dc911d7e7a804bfadabbbe147ab5a81e39f2c7dffd084dac";
    if sha256(&audio_bytes) != audio_sha256 {
        return Err("Historical damage route audio evidence changed".into());
    }
    let audio: Value = serde_json::from_slice(&audio_bytes).map_err(|error| error.to_string())?;
    let audio_endpoints = audio["endpoints"]
        .as_array()
        .ok_or("Missing damage route audio endpoints")?;
    if audio["sourceKind"] != "pre-audit28-rust-game-session-replay"
        || audio["routeSha256"] != sha256(&bytes)
        || audio_endpoints.len() != 93
    {
        return Err("Damage route audio evidence has the wrong source".into());
    }
    let mut serial = 0u32;
    for (index, endpoint) in audio_endpoints.iter().enumerate() {
        let seq = 13261 + index;
        let command = &route["commands"][seq - 1];
        let calls = if command["type"] == "battleTick" {
            endpoint["sounds"]
                .as_array()
                .ok_or("Missing recorded sounds")?
                .len()
                + endpoint["soundStops"]
                    .as_array()
                    .ok_or("Missing recorded sound stops")?
                    .len()
        } else {
            0
        };
        serial = serial.wrapping_add(calls as u32);
        if endpoint["seq"] != seq
            || endpoint["command"] != *command
            || endpoint["added"] != calls
            || endpoint["expectedSerial"] != serial
        {
            return Err(format!("Damage route audio count is inconsistent at {seq}"));
        }
    }
    let mut session = GameSession::from_content(content.clone())?;
    for record in [
        &route["source"],
        &route["checkpoint"],
        &route["target"]["before"],
        &route["target"]["after"],
    ] {
        let payload = record["payload"]
            .as_str()
            .ok_or("Missing damage route payload")?;
        if record["sha256"] != sha256(payload.as_bytes()) {
            return Err("Public damage route payload checksum differs".into());
        }
        session
            .validate_save(payload)
            .map_err(|error| format!("Recorded damage route save is invalid: {error:?}"))?;
    }
    let original = route["source"]["payload"].as_str().unwrap();
    let commands = route["commands"]
        .as_array()
        .ok_or("Missing damage route commands")?;
    let prefix = 13233;
    if route["formatVersion"] != 1
        || commands.len() != 13353
        || route["source"]["sha256"] != SOURCE_SHA256
        || route["checkpoint"]["sha256"] != CHECKPOINT_SHA256
        || route["checkpoint"]["commandPrefixLength"] != prefix
        || route["checkpoint"]["scenario"] != "battle-damage-text-opening"
    {
        return Err("Public damage route metadata differs".into());
    }
    if session.save() != original {
        return Err("Damage route must begin with the unmodified fresh session".into());
    }
    let mut checkpoint = None;
    for (index, value) in replay_inputs(commands)?.iter().enumerate() {
        let command: GameCommand =
            serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
        if matches!(
            command,
            GameCommand::Cheat { .. } | GameCommand::RollDice { value: Some(_), .. }
        ) {
            return Err("The natural damage route must not use cheats or forced dice".into());
        }
        if command.seq() != session.snapshot().last_seq + 1 {
            return Err(format!("Damage route command {index}: nonsequential input"));
        }
        let response = session.dispatch(command);
        if !response.ok {
            return Err(format!(
                "Damage route command {index}: {:?}",
                response.error
            ));
        }
        if index + 1 == prefix {
            let payload = session.save();
            session
                .validate_save(&payload)
                .map_err(|error| format!("Invalid opening: {error:?}"))?;
            let recorded = route["checkpoint"]["payload"].as_str().unwrap();
            let fresh: Value = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            let mut expected: Value = serde_json::from_str(recorded).map_err(|e| e.to_string())?;
            // The current save retains the last N1 choice labels across VMs.
            // Check the two park dialogue IDs in addition to every old field.
            if expected["state"].get("n1ChoiceTextSlots").is_some() {
                return Err("Historical opening unexpectedly contains N1 labels".into());
            }
            expected["state"]["n1ChoiceTextSlots"] = json!([13228, 13229, null, null]);
            if fresh["state"] != expected["state"]
                || ["format", "version", "contentHash"]
                    .iter()
                    .any(|key| fresh[key] != expected[key])
            {
                return Err("Natural damage route opening changed during fresh replay".into());
            }
            // Continue from the exact historical bytes imported by the browser.
            if !session.restore(recorded).ok || session.save() != recorded {
                return Err("Historical opening does not round-trip".into());
            }
            checkpoint = Some(recorded.to_owned());
        }
        if index + 1 >= commands.len() - 1 {
            let name = if index + 1 == commands.len() {
                "after"
            } else {
                "before"
            };
            verify_damage_route_target(
                &session,
                &route["target"][name],
                0,
                &audio_endpoints[index + 1 - 13261]["expectedSerial"],
            )?;
        }
        if index + 1 >= 13261 {
            let state: Value =
                serde_json::from_str(&session.save()).map_err(|error| error.to_string())?;
            verify_damage_route_audio(&state["state"], &audio_endpoints[index + 1 - 13261])?;
        }
    }
    // The last opening iteration changes phase but retains the VS picture.
    // Visible input needs one frame before the start control exists, then one
    // accepted Intro iteration before Playing. Move two milliseconds from the
    // following 101ms tick and prove every later recorded endpoint is unchanged.
    let checkpoint = checkpoint.ok_or("Damage route opening was not reached")?;
    let mut visible = GameSession::from_content(content.clone())?;
    if !visible.restore(&checkpoint).ok || visible.save() != checkpoint {
        return Err("Visible damage route could not restore the original opening".into());
    }
    let mut synchronous = GameSession::from_content(content.clone())?;
    if !synchronous.restore(&checkpoint).ok {
        return Err("Synchronous damage reference restore failed".into());
    }
    let mut bridge_count = 0;
    let mut matched_endpoints = 0;
    for (index, recorded) in commands.iter().enumerate().skip(prefix) {
        let seq = recorded["seq"].as_u64().unwrap();
        let response = synchronous
            .dispatch(serde_json::from_value(recorded.clone()).map_err(|error| error.to_string())?);
        if !response.ok {
            return Err(format!(
                "Synchronous damage reference {seq}: {:?}",
                response.error
            ));
        }
        if seq == 13260 {
            let before = visible.snapshot();
            let state = &before.pending.as_ref().ok_or("Missing opening battle")?["state"];
            if recorded["action"] != "continue"
                || state["phase"] != "intro"
                || state["showOpening"] != true
                || state["clockMs"] != 26
            {
                return Err("Visible damage route reached the wrong opening boundary".into());
            }
            let response = visible.send(GameCommand::BattleTick {
                seq: 0,
                elapsed_ms: 1,
                pointer: None,
            });
            if !response.ok {
                return Err(format!(
                    "Visible opening frame failed: {:?}",
                    response.error
                ));
            }
            let snapshot = visible.snapshot();
            let state = &snapshot.pending.as_ref().ok_or("Missing visible intro")?["state"];
            if state["phase"] != "intro" || state["showOpening"] != false || state["clockMs"] != 27
            {
                return Err("Visible damage route did not expose the start control".into());
            }
            bridge_count += 1;
        }
        let mut value = recorded.clone();
        value["seq"] = json!(visible.snapshot().last_seq + 1);
        let request_before: Value =
            serde_json::from_str(&visible.save()).map_err(|error| error.to_string())?;
        if seq == 13260 {
            value["action"] = json!("requestStart");
        }
        if seq == 13261 {
            if value["type"] != "battleTick" || value["elapsedMs"] != 101 {
                return Err("Visible damage route cannot split the expected next tick".into());
            }
            value["elapsedMs"] = json!(99);
        }
        let command = serde_json::from_value(value).map_err(|error| error.to_string())?;
        let response = visible.dispatch(command);
        if !response.ok {
            return Err(format!("Visible damage route {seq}: {:?}", response.error));
        }
        if seq == 13260 {
            let staged: Value =
                serde_json::from_str(&visible.save()).map_err(|error| error.to_string())?;
            let mut expected = request_before["state"].clone();
            for key in ["lastSeq", "revision"] {
                expected[key] = json!(expected[key].as_u64().unwrap() + 1);
            }
            for pointer in ["/pending/state", "/hostActivity/game"] {
                expected.pointer_mut(pointer).unwrap()["pendingStart"] = json!(true);
            }
            if staged["state"] != expected {
                return Err("Start request changed more than its pending input".into());
            }
            let response = visible.send(GameCommand::BattleTick {
                seq: 0,
                elapsed_ms: 1,
                pointer: None,
            });
            if !response.ok {
                return Err(format!("Accepted Intro frame failed: {:?}", response.error));
            }
            for key in ["lastSeq", "revision"] {
                expected[key] = json!(expected[key].as_u64().unwrap() + 1);
            }
            for pointer in ["/pending/state", "/hostActivity/game"] {
                let game = expected.pointer_mut(pointer).unwrap();
                game["clockMs"] = json!(28);
                game["drawnScene"] = json!({"phase":"intro","text":game["text"]});
                game["phase"] = json!("playing");
                game["text"] = json!("");
                game["paletteResource"] = game["tracks"]["strong"]["resource"].clone();
                game.as_object_mut().unwrap().remove("pendingStart");
            }
            expected["pending"]["text"] = json!("");
            let accepted: Value =
                serde_json::from_str(&visible.save()).map_err(|error| error.to_string())?;
            if accepted["state"] != expected {
                return Err(
                    "Accepted Intro frame changed cards, tracks, RNG or other business state"
                        .into(),
                );
            }
            bridge_count += 1;
        }
        if seq >= 13261 {
            let actual: Value =
                serde_json::from_str(&visible.save()).map_err(|error| error.to_string())?;
            let mut reference: Value =
                serde_json::from_str(&synchronous.save()).map_err(|error| error.to_string())?;
            let audio_endpoint = &audio_endpoints[(seq - 13261) as usize];
            verify_damage_route_audio(&actual["state"], audio_endpoint)?;
            verify_damage_route_audio(&reference["state"], audio_endpoint)?;
            for key in ["lastSeq", "revision"] {
                reference["state"][key] =
                    json!(reference["state"][key].as_u64().unwrap() + bridge_count);
            }
            if actual["state"] != reference["state"] {
                return Err(format!(
                    "Visible damage route differs at complete recorded endpoint {seq}"
                ));
            }
            matched_endpoints += 1;
        }
        if index + 1 >= commands.len() - 1 {
            let name = if index + 1 == commands.len() {
                "after"
            } else {
                "before"
            };
            verify_damage_route_target(
                &visible,
                &route["target"][name],
                2,
                &audio_endpoints[index + 1 - 13261]["expectedSerial"],
            )?;
        }
    }
    if bridge_count != 2 || matched_endpoints != 93 {
        return Err(
            "Visible damage route must verify both Intro frames and all 93 later endpoints".into(),
        );
    }
    let mut summary = write_scenario(
        directory,
        "battle-damage-text-opening",
        &mut session,
        checkpoint,
        source,
        Some(sha256(&bytes)),
    )?;
    summary["publicSourceSha256"] = json!(SOURCE_SHA256);
    summary["publicCommandPrefix"] = json!(prefix);
    summary["publicCommandCount"] = json!(commands.len());
    summary["recordedTargetSha256"] = route["target"]["after"]["sha256"].clone();
    summary["onlyAddedPresentationFields"] =
        json!(["drawnHud.damage", "drawnHud.powers", "soundSerial"]);
    summary["audioSerialEvidence"] = json!({"source":audio_source,"sha256":audio_sha256,
        "sourceKind":audio["sourceKind"],"matchedCompleteEndpoints":93,"targetSerials":[106,107]});
    summary["visibleInputCommandCount"] = json!(122);
    summary["visibleInputBridge"] = json!({"beforeRecordedSeq":13260,"milliseconds":1,
        "acceptedInputMilliseconds":1,"startAction":"requestStart",
        "fromRecordedTick":13261,"remainingMilliseconds":99,"extraCommands":2,
        "matchedCompleteEndpoints":93});
    Ok(summary)
}

/// Optional maps and activities captured by complete_life's public commands. They already use
/// the production save format; unlike original evidence, these are never decoded
/// through the test-only raw-state conversion helper.
fn export_public_captures(
    root: &Path,
    directory: &Path,
    content: &Value,
    category: &str,
) -> Result<Vec<Value>, String> {
    let mut summaries = Vec::new();
    let mut exported = BTreeSet::new();
    for route in ["", "university", "lost"] {
        let map_directory = root.join("output/life-probes").join(route).join(category);
        if !map_directory.exists() {
            continue;
        }
        let mut paths = fs::read_dir(&map_directory)
            .map_err(|error| format!("{}: {error}", map_directory.display()))?
            .map(|entry| {
                entry
                    .map(|entry| entry.path())
                    .map_err(|error| error.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        paths.sort();
        for path in paths {
            let Some(id) = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".state.json"))
            else {
                continue;
            };
            let payload = virtual_life_integration::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let mut session = GameSession::from_content(content.clone())?;
            let restored = session.restore(&payload);
            if !restored.ok {
                return Err(format!(
                    "{}: invalid public save: {:?}",
                    path.display(),
                    restored.error
                ));
            }
            let snapshot = session.snapshot();
            if category == "maps" {
                if snapshot.phase != "playing"
                    || snapshot.pending.is_some()
                    || snapshot.map_id.as_deref() != Some(id)
                {
                    return Err(format!(
                        "{}: expected idle playing map {id}",
                        path.display()
                    ));
                }
            } else if snapshot.pending.is_none() {
                return Err(format!(
                    "{}: expected a pending public activity",
                    path.display()
                ));
            }
            if session.save() != payload {
                return Err(format!(
                    "{}: public save is not canonically stable",
                    path.display()
                ));
            }
            // Validate every source, but export one deterministic state per id.
            if !exported.insert(id.to_owned()) {
                continue;
            }
            let source = path
                .strip_prefix(root)
                .map_err(|error| error.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let source_hash = sha256(payload.as_bytes());
            summaries.push(write_scenario(
                directory,
                &format!(
                    "{}-{id}",
                    if category == "maps" {
                        "map"
                    } else {
                        "activity"
                    }
                ),
                &mut session,
                payload,
                &source,
                Some(source_hash),
            )?);
        }
    }
    Ok(summaries)
}
fn export_public_fortune_scroll(directory: &Path, content: &Value) -> Result<Value, String> {
    let mut session = GameSession::from_content(content.clone())?;
    for command in [
        GameCommand::NewGame {
            seq: 0,
            profile: Profile {
                name: "滚动回归".into(),
                sex: "male".into(),
                birth_month: 1,
                birth_day: 1,
                blood_type: "A".into(),
            },
            seed: 31,
            length_preset: None,
        },
        GameCommand::Cheat {
            seq: 0,
            code: "workstar".into(),
        },
        GameCommand::RollDice {
            seq: 0,
            value: Some(6),
        },
    ] {
        let response = session.send(command);
        if !response.ok {
            return Err(format!("Fortune scroll route: {:?}", response.error));
        }
    }
    let view = session
        .snapshot()
        .native_view
        .ok_or("Fortune scroll route did not reach a shop")?;
    if view["kind"] != "statShop" {
        return Err("Fortune scroll route reached the wrong shop".into());
    }
    let exit = view["exitIndex"]
        .as_u64()
        .ok_or("Fortune scroll route shop has no exit")? as usize;
    for command in [
        GameCommand::ChooseOption {
            seq: 0,
            index: exit,
        },
        GameCommand::RollDice {
            seq: 0,
            value: Some(7),
        },
    ] {
        let response = session.send(command);
        if !response.ok {
            return Err(format!("Fortune scroll route: {:?}", response.error));
        }
    }
    let view = session
        .snapshot()
        .native_view
        .ok_or("Fortune scroll route did not reach a questionnaire")?;
    if view["kind"] != "fortune" || view["recordId"] != 48 {
        return Err("Fortune scroll route did not reach original questionnaire 48".into());
    }
    let payload = session.save();
    write_scenario(
        directory,
        "activity-native-fortune-long-scroll",
        &mut session,
        payload,
        "public commands: NewGame(seed=31), Cheat(workstar), RollDice(6), ChooseOption(exit), RollDice(7)",
        None,
    )
}

fn run() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let directory = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("output/bevy-scenarios"));
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let mut content = read(&root.join("assets/catalog/maps.json"))?;
    for name in ["events", "rules", "questionnaires"] {
        content[name] = read(&root.join(format!("assets/catalog/{name}.json")))?;
    }
    let mut paths = fs::read_dir(root.join("tests/fixtures"))
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("browser-")
                        && name.ends_with(".json")
                        // Public command traces and their audio evidence are verified below.
                        && name != "browser-battle-retained-route.json"
                        && name != "browser-battle-damage-text-route.json"
                        && name != "browser-battle-damage-audio-calls.json"
                })
        })
        .collect::<Vec<_>>();
    paths.sort();
    let mut summaries = Vec::new();
    for path in paths {
        let name = path
            .file_stem()
            .and_then(|value| value.to_str())
            .ok_or("Invalid fixture filename")?;
        let id = name
            .strip_prefix("browser-")
            .ok_or("Invalid evidence filename")?;
        let evidence = read(&path)?;
        let mut session = GameSession::from_content(content.clone())?;
        // A public route can bundle its untouched save envelope with receipts
        // and original command captures. Verify the same payload as a bare save.
        let evidence = if let Some(envelope) = evidence.get("envelopeJson") {
            let raw = envelope
                .as_str()
                .ok_or_else(|| format!("{id}: invalid envelopeJson"))?;
            let save: Value = serde_json::from_str(raw).map_err(|err| format!("{id}: {err}"))?;
            if save["format"] != "virtual-life-bevy-save"
                || save["version"] != 1
                || save["contentId"] != session.content_identity()
                || !save["payload"].is_string()
            {
                return Err(format!("{id}: invalid bundled save envelope"));
            }
            save
        } else {
            evidence
        };
        let payload = if let Some(payload) = evidence["payload"].as_str() {
            // Public-command captures already have a production save and its
            // inner checksum. Keep those exact bytes instead of converting
            // them through the test-only raw-state importer.
            if evidence["checksum"] != sha256(payload.as_bytes()) {
                return Err(format!("{id}: public payload checksum differs"));
            }
            payload.to_owned()
        } else {
            let state = evidence
                .get("state")
                .ok_or_else(|| format!("{} has no domain state", path.display()))?
                .clone();
            session
                .save_test_state(state)
                .map_err(|error| format!("{id}: {error}"))?
        };
        let source = format!("tests/fixtures/{name}.json");
        let source_hash =
            sha256(&virtual_life_integration::read(&path).map_err(|error| error.to_string())?);
        summaries.push(write_scenario(
            &directory,
            id,
            &mut session,
            payload,
            &source,
            Some(source_hash),
        )?);
    }
    // Frame and audio oracles pin exact public checkpoints. Keep them separate
    // from the current walkthrough, which can reach the same activity on a
    // different turn with different cards, RNG and presentation state.
    for id in [
        "battle-ordinary-playing",
        "battle-ordinary-result",
        "battle-ordinary-reward",
        "event-choice",
        "minigame-firebee-playing",
        "minigame-tracking-reward",
        "native-fortune-question",
    ] {
        let source = format!("tests/fixtures/public-captures/{id}.state.json");
        let payload = virtual_life_integration::read_to_string(root.join(&source))
            .map_err(|error| format!("{source}: {error}"))?;
        let hash = sha256(payload.as_bytes());
        let mut session = GameSession::from_content(content.clone())?;
        summaries.push(write_scenario(
            &directory,
            &format!("recorded-{id}"),
            &mut session,
            payload,
            &source,
            Some(hash),
        )?);
    }
    // Public-command seeds provide basic map entry independent of converted evidence.
    for seed in [1, 4] {
        let mut session = GameSession::from_content(content.clone())?;
        let response = session.send(GameCommand::NewGame {
            length_preset: None,
            seq: 0,
            profile: Profile {
                name: format!("回归{seed}"),
                sex: if seed == 1 { "male" } else { "female" }.into(),
                birth_month: 1,
                birth_day: 1,
                blood_type: "A".into(),
            },
            seed,
        });
        if !response.ok {
            return Err(format!("seed {seed}: {:?}", response.error));
        }
        let payload = session.save();
        summaries.push(write_scenario(
            &directory,
            &format!("newgame-seed-{seed}"),
            &mut session,
            payload,
            "public commands: NewGame",
            None,
        )?);
        let response = session.send(GameCommand::OpenStatus { seq: 0 });
        if !response.ok {
            return Err(format!("seed {seed} open status: {:?}", response.error));
        }
        let response = session.send(GameCommand::StatusAction {
            seq: 0,
            action: "close".into(),
            page: None,
            delta: None,
            index: None,
        });
        if !response.ok {
            return Err(format!("seed {seed} close status: {:?}", response.error));
        }
        if session.snapshot().pending.is_some() || session.snapshot().phase != "playing" {
            return Err(format!(
                "seed {seed}: public commands did not return to the map"
            ));
        }
        let payload = session.save();
        summaries.push(write_scenario(
            &directory,
            &format!("map-seed-{seed}"),
            &mut session,
            payload,
            "public commands: NewGame, OpenStatus, StatusAction(close)",
            None,
        )?);
    }
    summaries.push(export_public_fortune_scroll(&directory, &content)?);
    summaries.push(export_retained_battle_route(&root, &directory, &content)?);
    summaries.push(export_damage_text_battle_route(
        &root, &directory, &content,
    )?);
    summaries.extend(export_public_captures(&root, &directory, &content, "maps")?);
    summaries.extend(export_public_captures(
        &root,
        &directory,
        &content,
        "activities",
    )?);
    for id in [
        "n1-dynamic",
        "n1-expression",
        "birthday-before",
        "payday-promotion",
        "payday-demotion",
        "payday-mastery",
        "life-notice-10",
        "life-notice-3",
    ] {
        let mut session = GameSession::from_content(content.clone())?;
        let response = session.send(GameCommand::NewGame {
            length_preset: None,
            seq: 0,
            profile: Profile {
                name: "表现回归".into(),
                sex: "male".into(),
                birth_month: 1,
                birth_day: 1,
                blood_type: "A".into(),
            },
            seed: 1,
        });
        if !response.ok {
            return Err(format!("Evidence player: {:?}", response.error));
        }
        let payload = session.presentation_evidence(id)?;
        summaries.push(write_scenario(
            &directory,
            id,
            &mut session,
            payload,
            "isolated original N1 instructions and explicit presentation preconditions",
            None,
        )?);
    }
    let index = json!({"format":"virtual-life-bevy-browser-scenarios","version":1,"savedAt":SAVED_AT,"scenarios":summaries});
    fs::write(
        directory.join("manifest.json"),
        serde_json::to_vec_pretty(&index).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    println!(
        "Validated and exported {} fresh-save browser scenarios to {}",
        index["scenarios"].as_array().unwrap().len(),
        directory.display()
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("Scenario export failed: {error}");
        std::process::exit(1);
    }
}
