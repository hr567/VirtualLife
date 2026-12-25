//! Reproducible housing purchase evidence through production commands only.
//! Starts from a whole-life capture, leaves the shop, uses the original money
//! and die cheats on the idle map, then plays forward to another housing visit.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};
use virtual_life_core::engine::Runtime;

const SOURCE: &str = "output/life-probes/activities/native-housing-purchase.state.json";
const FIXTURE: &str = "tests/fixtures/browser-housing-public.json";
const LIMIT: usize = 20_000;

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
fn action(kind: &str, name: &str, index: usize) -> Value {
    json!({"type":format!("{kind}Action"),"action":name,"index":index})
}
fn tick(kind: &str) -> Value {
    json!({"type":format!("{kind}Tick"),"elapsedMs":71})
}
/// The standard-route public choices from complete_life::command. This local
/// driver has no reference to mutable State, LegacyPlayer or ReplayRng.
fn next_command(snapshot: &Value, iteration: usize) -> Result<Value, String> {
    let pending = &snapshot["pending"];
    let state = &pending["state"];
    let phase = state["phase"].as_str().unwrap_or("");
    Ok(match pending["kind"].as_str().unwrap_or("") {
        "dialogue" => json!({"type":"advanceEvent"}),
        "allocation" => json!({"type":"allocateStats","allocations":pending["defaults"]}),
        "choice" => {
            let eligible = pending["options"]
                .as_array()
                .ok_or("Choice without options")?
                .iter()
                .filter(|option| option["disabled"] != true)
                .collect::<Vec<_>>();
            let selected = eligible
                .iter()
                .find(|option| {
                    option["text"]
                        .as_str()
                        .is_some_and(|text| text.contains("进入社会"))
                })
                .or_else(|| {
                    eligible.iter().find(|option| {
                        option["text"]
                            .as_str()
                            .is_some_and(|text| text.contains("离开"))
                    })
                })
                .or_else(|| eligible.first())
                .ok_or("Choice has no enabled options")?;
            json!({"type":"chooseOption","index":selected["index"]})
        }
        "relationship" => action("relationship", "close", 0),
        "minigame" => match (pending["game"].as_str().unwrap_or(""), phase) {
            ("tracking", "memorize") => action("minigame", "startShuffle", 0),
            ("tracking", "choose") => action("minigame", "choose", (iteration + 1) % 5),
            ("spiritSlots", "spinning") => action("minigame", "stop", 0),
            (_, "ready" | "help") => action("minigame", "start", 0),
            ("gas", "playing") => action("minigame", "throw", 0),
            _ => tick("minigame"),
        },
        "competition" => match phase {
            "menu" => action("competition", "choose", 1),
            "intro" | "quizIntro" | "quizResult" => action("competition", "continue", 0),
            "quizQuestion" => action("competition", "answer", (iteration + 1) % 4),
            _ => tick("competition"),
        },
        "battle" if pending["game"] == "ordinary" => {
            if state["help"] == true || phase == "intro" {
                action("battle", "continue", 0)
            } else if phase == "reward" {
                action("battle", "finishRewardAnimation", 0)
            } else {
                tick("battle")
            }
        }
        kind => return Err(format!("No housing route driver for {kind}: {pending}")),
    })
}

fn run() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let check = env::args().any(|arg| arg == "--check");
    let recorded: Option<Value> = check
        .then(|| virtual_life_integration::read_to_string(root.join(FIXTURE)))
        .transpose()
        .map_err(|error| error.to_string())?
        .map(|text| serde_json::from_str(&text))
        .transpose()
        .map_err(|error| error.to_string())?;
    let source = match &recorded {
        Some(evidence) => evidence["evidence"]["source"]["payload"]
            .as_str()
            .ok_or("Housing evidence has no exact source payload")?
            .to_owned(),
        None => virtual_life_integration::read_to_string(root.join(SOURCE))
            .map_err(|error| error.to_string())?,
    };
    let source_hash = sha256(source.as_bytes());
    if let Some(recorded) = &recorded
        && recorded["evidence"]["source"]["sha256"] != source_hash
    {
        return Err("Housing evidence source checksum differs".into());
    }
    let mut catalog: Value = serde_json::from_str(
        &virtual_life_integration::read_to_string(root.join("assets/catalog/maps.json"))
            .map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    for name in ["events", "rules", "questionnaires"] {
        catalog[name] = serde_json::from_str(
            &virtual_life_integration::read_to_string(
                root.join(format!("assets/catalog/{name}.json")),
            )
            .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    }
    let mut runtime = Runtime::new(&catalog.to_string())?;
    let restored: Value =
        serde_json::from_str(&runtime.restore(&source)).map_err(|error| error.to_string())?;
    if restored["ok"] != true {
        return Err(format!(
            "Housing source restore failed: {}",
            restored["error"]
        ));
    }
    let mut snapshot = restored["snapshot"].clone();
    if snapshot["nativeView"]["kind"] != "housing"
        || snapshot["nativeView"]["housing"]["investmentStage"] != 0
    {
        return Err("Source must be a public visit before buying any house".into());
    }
    let mut commands = Vec::new();
    let mut die_ready = false;
    let mut pending_tick = None;
    for iteration in 0..LIMIT {
        if !commands.is_empty()
            && snapshot["nativeView"]["kind"] == "housing"
            && snapshot["nativeView"]["housing"]["investmentStage"] == 0
            && snapshot["stats"]["money"].as_i64().unwrap_or(0) > 60_000
        {
            break;
        }
        let mut command = if iteration == 0 {
            json!({"type":"chooseOption","index":4})
        } else if let Some(kind) = pending_tick.take() {
            tick(kind)
        } else if snapshot["phase"] == "playing" && snapshot["pending"].is_null() {
            if snapshot["stats"]["money"].as_i64().unwrap_or(0) <= 80_000 {
                die_ready = false;
                json!({"type":"cheat","code":"dollarok"})
            } else if !die_ready {
                die_ready = true;
                json!({"type":"cheat","code":"workstar"})
            } else {
                die_ready = false;
                json!({"type":"rollDice","value":snapshot["turn"].as_u64().unwrap_or(0)%8+1})
            }
        } else {
            next_command(&snapshot, iteration)?
        };
        command["seq"] = json!(
            snapshot["lastSeq"]
                .as_u64()
                .ok_or("Snapshot has no sequence")?
                + 1
        );
        let timed = command["type"]
            .as_str()
            .is_some_and(|kind| kind.ends_with("Tick"));
        let response: Value = serde_json::from_str(&runtime.dispatch(&command.to_string()))
            .map_err(|error| error.to_string())?;
        if response["ok"] != true {
            return Err(format!("Public command {command}: {}", response["error"]));
        }
        commands.push(command);
        snapshot = response["snapshot"].clone();
        // Like complete_life, consume an actual game frame after an action.
        // Reward skips, throws and stopped reels only finish on their next tick.
        if !timed {
            pending_tick = match snapshot["pending"]["kind"].as_str() {
                Some("minigame") => Some("minigame"),
                Some("competition") => Some("competition"),
                Some("battle") => Some("battle"),
                Some("relationship") => Some("relationship"),
                _ => None,
            };
        }
        if iteration % 1000 == 999 {
            eprintln!(
                "{} commands: turn {}, tile {}, {}:{}",
                commands.len(),
                snapshot["turn"],
                snapshot["tileId"],
                snapshot["pending"]["kind"],
                snapshot["pending"]["state"]["phase"]
            );
        }
    }
    if snapshot["nativeView"]["kind"] != "housing"
        || snapshot["nativeView"]["housing"]["investmentStage"] != 0
        || snapshot["stats"]["money"].as_i64().unwrap_or(0) <= 60_000
    {
        return Err(format!(
            "No affordable public housing visit within {LIMIT} commands: turn {}, tile {}, {}:{}",
            snapshot["turn"],
            snapshot["tileId"],
            snapshot["pending"]["kind"],
            snapshot["pending"]["state"]["phase"]
        ));
    }
    for key in ["charm", "morality", "intelligence", "stamina"] {
        if snapshot["stats"][key].as_i64().ok_or("Missing attribute")? > 9849 {
            return Err(format!(
                "{key} is too close to the cap for the three-digit browser test"
            ));
        }
    }
    let payload = runtime.serialize();
    let domain: Value = serde_json::from_str(&payload).map_err(|error| error.to_string())?;
    let evidence = json!({
        "format":"virtual-life-bevy-save", "version":1,
        "savedAt":"2026-11-16T00:00:00.000Z", "contentId":domain["contentHash"],
        "checksum":sha256(payload.as_bytes()), "payload":payload,
        "evidence":{
            "method":"Production restore and public commands only; no domain/RNG writes or original GUI execution",
            "source":{"path":SOURCE,"sha256":source_hash,"payload":source},
            "commands":commands,"commandCount":commands.len(),"limit":LIMIT,
            "mapId":snapshot["mapId"],"tileId":snapshot["tileId"],"turn":snapshot["turn"],
            "stats":snapshot["stats"]
        }
    });
    if let Some(recorded) = recorded {
        if recorded != evidence {
            return Err(
                "Replayed public housing evidence differs from the checked-in fixture".into(),
            );
        }
    } else {
        fs::write(
            root.join(FIXTURE),
            serde_json::to_vec_pretty(&evidence).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    }
    println!(
        "{} public housing: {} commands, turn {}, tile {}, stats {}",
        if check { "verified" } else { "exported" },
        commands.len(),
        snapshot["turn"],
        snapshot["tileId"],
        snapshot["stats"]
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
