use super::*;

pub(in crate::presentation) fn valid_reward_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::{
        fire::FireGame, firebee::FirebeeGame, fist::FistGame, gas::GasGame, hammer::HammerGame,
        minigames::TrackingGame,
    };
    let pending = &cue.data["snapshot"]["pending"];
    let state = &pending["state"];
    if cue.frame != 0
        || cue.motion.is_some()
        || cue.audio.is_some()
        || s(pending, "/kind") != "minigame"
        || s(state, "/phase") != "finished"
        || !b(state, "/reward/finished")
        || n(state, "/reward/valuePhase") != 3
        || !(1..=10).contains(&n(state, "/reward/digitCount"))
    {
        return false;
    }
    // Validate the typed completed state before allowing a restored cue to
    // select resources. Only the already-completed draw is retained; it never
    // returns to the domain or consumes RNG.
    match s(pending, "/game") {
        "fire" => serde_json::from_value::<FireGame>(state.clone())
            .is_ok_and(|game| game.reward_started && game.finished),
        "firebee" => serde_json::from_value::<FirebeeGame>(state.clone()).is_ok(),
        "fist" => serde_json::from_value::<FistGame>(state.clone()).is_ok(),
        "gas" => serde_json::from_value::<GasGame>(state.clone()).is_ok(),
        "hammer" => {
            serde_json::from_value::<HammerGame>(state.clone()).is_ok()
                && cue.data["pressed"].is_boolean()
                && cue.data["pointer"].as_array().is_some_and(|point| {
                    point.len() == 2
                        && point
                            .iter()
                            .all(|value| value.as_i64().is_some_and(|n| i32::try_from(n).is_ok()))
                })
        }
        "tracking" => serde_json::from_value::<TrackingGame>(state.clone()).is_ok(),
        _ => false,
    }
}

pub(in crate::presentation) fn compose_reward_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    cue: &NativeCue,
    ui: &PresentationState,
) {
    let mut snapshot = cue.data["snapshot"].clone();
    // 00453C65 returns without drawing its description/animation/digits, but
    // every caller still submits the surface drawn in this last iteration.
    // Fire and hammer retain their updated actors, fist retains its frozen
    // playfield, and the other three use only a full background. This is a
    // presentation projection, not a domain phase.
    let fire = s(&snapshot, "/pending/game") == "fire";
    snapshot["pending"]["state"]["phase"] = json!(if fire { "playing" } else { "reward" });
    if s(&snapshot, "/pending/game") == "hammer" {
        let mut sampled_ui = ui.clone();
        sampled_ui.pointer = (n(&cue.data, "/pointer/0"), n(&cue.data, "/pointer/1"));
        sampled_ui.pressed = b(&cue.data, "/pressed").then(|| "hammer-terminal".into());
        compose(f, c, &snapshot, &sampled_ui);
    } else {
        compose(f, c, &snapshot, ui);
    }
    f.controls.clear();
    f.tick = None;
}

pub(in crate::presentation) fn valid_hammer_loss_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::hammer::{HammerGame, HammerPhase};
    let pending = &cue.data["snapshot"]["pending"];
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(pending, "/kind") == "minigame"
        && s(pending, "/game") == "hammer"
        && serde_json::from_value::<HammerGame>(pending["state"].clone()).is_ok_and(|game| {
            game.phase == HammerPhase::Finished
                && game.loss_frame == 33
                && game.score < HammerGame::PASS_SCORE
                && game.reward.is_none()
        })
        && cue.data["pressed"].is_boolean()
        && cue.data["pointer"].as_array().is_some_and(|point| {
            point.len() == 2
                && point
                    .iter()
                    .all(|value| value.as_i64().is_some_and(|n| i32::try_from(n).is_ok()))
        })
}

pub(in crate::presentation) fn valid_fire_loss_frame(cue: &NativeCue) -> bool {
    use virtual_life_core::fire::{FireGame, FirePhase};
    let pending = &cue.data["snapshot"]["pending"];
    cue.frame == 0
        && cue.motion.is_none()
        && cue.audio.is_none()
        && s(pending, "/kind") == "minigame"
        && s(pending, "/game") == "fire"
        && serde_json::from_value::<FireGame>(pending["state"].clone()).is_ok_and(|game| {
            game.phase == FirePhase::Finished
                && game.finished
                && game.failed
                && game.loss_banner
                && game.loss_frame == 33
                && !game.loss_animation
                && !game.reward_started
                && game.reward.is_none()
        })
}

pub(in crate::presentation) fn compose_fire_loss_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    cue: &NativeCue,
    ui: &PresentationState,
) {
    compose(f, c, &cue.data["snapshot"], ui);
    f.controls.clear();
    f.tick = None;
}

pub(in crate::presentation) fn compose_hammer_loss_frame(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    cue: &NativeCue,
    ui: &PresentationState,
) {
    let mut snapshot = cue.data["snapshot"].clone();
    snapshot["pending"]["state"]["phase"] = json!("lost");
    let mut sampled_ui = ui.clone();
    sampled_ui.pointer = (n(&cue.data, "/pointer/0"), n(&cue.data, "/pointer/1"));
    sampled_ui.pressed = b(&cue.data, "/pressed").then(|| "hammer-terminal".into());
    compose(f, c, &snapshot, &sampled_ui);
    f.controls.clear();
    f.tick = None;
}
