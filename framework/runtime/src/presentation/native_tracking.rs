//! Last native actor drawing, sampled before the rules advance its coordinates.
use super::*;
use virtual_life_core::minigames::{TrackingGame, TrackingObject};

fn objects(state: &Value) -> Option<[TrackingObject; 5]> {
    serde_json::from_value(state["objects"].clone()).ok()
}
pub(super) fn current<'a>(
    state: &Value,
    ui: &'a PresentationState,
) -> Option<&'a TrackingActorFrame> {
    let draw = ui.runtime.tracking_actor_frame.as_ref()?;
    (u64::from(draw.round) == state["round"].as_u64()?
        && draw.revealed_target as u64 == state["revealedTarget"].as_u64()?
        && draw.phase == s(state, "/phase")
        && draw.after == objects(state)?)
    .then_some(draw)
}
pub(super) fn capture(
    c: &SceneContent<'_>,
    previous: &Value,
    next: &Value,
    ui: &mut PresentationState,
) {
    if s(next, "/pending/game") != "tracking" {
        ui.runtime.tracking_actor_frame = None;
        clear_clocks(ui);
        return;
    }
    if s(previous, "/pending/game") != "tracking" {
        clear_clocks(ui);
    }
    let old = &previous["pending"]["state"];
    let new = &next["pending"]["state"];
    let (before, after) = match (objects(old), objects(new)) {
        (Some(a), Some(b)) => (a, b),
        _ => {
            ui.runtime.tracking_actor_frame = None;
            return;
        }
    };
    let (from, to) = (s(old, "/phase"), s(new, "/phase"));
    let context = s(previous, "/pending/game") == "tracking"
        && old["round"] == new["round"]
        && old["revealedTarget"] == new["revealedTarget"];
    let active = matches!(
        (from, to),
        ("reveal", "reveal" | "memorize")
            | ("shuffle", "shuffle" | "settle")
            | ("settle", "settle" | "choose" | "summary")
    );
    let sleep_return = from == "shuffleWait" && to == "shuffle";
    let draw = if from == "roundResult" && to == "reveal" && old["round"] != new["round"] {
        // An automatic transition has already moved the new actors once.
        // An explicit nextRound only initializes them and has no frame to retain.
        let start = TrackingGame::reveal_start_objects();
        (start != after).then_some((start, to))
    } else if context && (active && (before != after || from != to) || sleep_return) {
        Some((before, if sleep_return { to } else { from }))
    } else {
        None
    };
    if let Some((before, draw_phase)) = draw
        && let (Some(round), Some(target)) = (
            new["round"].as_u64().and_then(|r| u8::try_from(r).ok()),
            new["revealedTarget"].as_u64().filter(|t| *t < 5),
        )
    {
        ui.runtime.tracking_actor_frame = Some(TrackingActorFrame {
            round,
            revealed_target: target as usize,
            phase: to.into(),
            draw_phase: draw_phase.into(),
            before,
            after,
            transformed: ui.runtime.tracking_round == i32::from(round)
                && ui.runtime.tracking_transformed,
        });
        return;
    }
    if context
        && (from == "help"
            || to == "help"
            || from == to && ["reveal", "shuffle", "settle"].contains(&from))
    {
        return;
    }
    let prime = context && from == "memorize" && to == "shuffleWait" && current(old, ui).is_some();
    ui.runtime.tracking_actor_frame = None;
    if prime {
        // The next native function paints standing frame zero before its input
        // returns into Sleep. A frozen test/input sample may take that click
        // without another positive clock step between the two functions.
        super::clocks::update_animations(c, previous, ui, 0);
    }
}

fn clear_clocks(ui: &mut PresentationState) {
    ui.runtime.tracking_actor_clocks.clear();
    ui.runtime.tracking_idle_finished_before_draw = None;
}

fn clock_key(state: &Value, ui: &PresentationState, id: &str, resource: &str) -> Option<String> {
    let index = id
        .strip_prefix("tracking-object-")?
        .parse::<usize>()
        .ok()
        .filter(|i| *i < 5)?;
    if ["install/gbs/gbu12.flc", "install/gbs/gbn02.flc"].contains(&resource) {
        return Some(format!("shared:{resource}"));
    }
    if !TrackingGame::SPRITES.contains(&resource.strip_prefix("install/")?) {
        return None;
    }
    let sampled = current(state, ui);
    let phase = sampled.map_or(s(state, "/phase"), |f| f.draw_phase.as_str());
    // 004284xx draws a finished mover through the standing destination pointer.
    let owner = if resource == "install/gbs/gbu01.flc" && phase == "settle" {
        sampled.map(|f| f.before[index].destination).or_else(|| {
            state["objects"][index]["destination"]
                .as_u64()
                .map(|v| v as usize)
        })?
    } else {
        index
    };
    (owner < 5).then(|| format!("{owner}:{resource}"))
}

fn seed_clocks(snapshot: &Value, ui: &mut PresentationState) {
    // Old captures have only their currently visible projection. Preserve that
    // known frame/deadline; a missing dormant object has no recoverable history.
    let old: Vec<_> = ui
        .runtime
        .animations
        .iter()
        .filter_map(|(id, clock)| {
            clock_key(&snapshot["pending"]["state"], ui, id, &clock.resource)
                .map(|key| (key, clock.clone()))
        })
        .collect();
    for (key, clock) in old {
        ui.runtime.tracking_actor_clocks.entry(key).or_insert(clock);
    }
}

pub(super) fn reset_transform(ui: &mut PresentationState) {
    let key = "shared:install/gbs/gbu12.flc";
    if !ui.runtime.tracking_actor_clocks.contains_key(key)
        && let Some(clock) = ui
            .runtime
            .animations
            .values()
            .find(|c| c.resource == "install/gbs/gbu12.flc")
            .cloned()
    {
        ui.runtime.tracking_actor_clocks.insert(key.into(), clock);
    }
    if let Some(clock) = ui.runtime.tracking_actor_clocks.get_mut(key) {
        // 004585A0 changes the decoded frame, not lastTick or initial.
        clock.frame = 0;
        clock.finished = false;
    }
}

fn idle(state: &Value) -> Option<(usize, u8)> {
    Some((
        state["idleAnimation"][0].as_u64().filter(|i| *i < 5)? as usize,
        state["idleAnimation"][1]
            .as_u64()
            .filter(|v| (5..=8).contains(v))? as u8,
    ))
}

pub(super) fn begin_clock_update(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    if s(snapshot, "/pending/game") != "tracking" {
        clear_clocks(ui);
        return;
    }
    seed_clocks(snapshot, ui);
    let state = &snapshot["pending"]["state"];
    let old = &ui.runtime.previous_snapshot["pending"]["state"];
    if let Some((index, 8)) = idle(state)
        && (idle(state) != idle(old) || n(state, "/idleElapsedMs") < n(old, "/idleElapsedMs"))
    {
        for (slot, sprite) in [(index, 8), (index + 1, 9)] {
            let resource = format!("install/{}", TrackingGame::SPRITES[sprite]);
            let key = format!("{slot}:{resource}");
            let clock = ui
                .runtime
                .tracking_actor_clocks
                .entry(key)
                .or_insert_with(|| AnimationClock {
                    resource,
                    initial: true,
                    ..Default::default()
                });
            clock.frame = 0;
            clock.finished = false;
        }
    }
    for clock in ui.runtime.tracking_actor_clocks.values_mut() {
        clock.elapsed_ms = clock.elapsed_ms.saturating_add(u64::from(elapsed_ms));
    }
    if ["help", "shuffleWait"].contains(&s(state, "/phase")) {
        return;
    }
    ui.runtime.tracking_idle_finished_before_draw = idle(state).filter(|(index, sprite)| {
        let resource = format!("install/{}", TrackingGame::SPRITES[usize::from(*sprite)]);
        ui.runtime
            .tracking_actor_clocks
            .get(&format!("{index}:{resource}"))
            .is_some_and(|clock| {
                clock.frame + 1 >= n(&c.media(&resource), "/frameCount").max(1) as u32
            })
    });
}

pub(super) fn update_owned_clock(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    sprite: &SceneSprite,
) -> bool {
    if s(snapshot, "/pending/game") != "tracking" {
        return false;
    }
    let Some(key) = clock_key(
        &snapshot["pending"]["state"],
        ui,
        &sprite.id,
        &sprite.resource_id,
    ) else {
        return false;
    };
    let Some(playback) = sprite.playback.as_ref() else {
        return false;
    };
    let frames = sprite
        .frame_count
        .unwrap_or_else(|| n(&c.media(&sprite.resource_id), "/frameCount").max(1) as u32);
    let clock = ui
        .runtime
        .tracking_actor_clocks
        .entry(key)
        .or_insert_with(|| AnimationClock {
            resource: sprite.resource_id.clone(),
            initial: true,
            ..Default::default()
        });
    if !clock.finished {
        if clock.initial && playback.immediate {
            clock.initial = false;
            clock.elapsed_ms = 0;
        } else if clock.elapsed_ms > u64::from(playback.interval_ms.max(1)) {
            clock.elapsed_ms = 0;
            if clock.initial {
                clock.initial = false;
            } else {
                clock.frame = (clock.frame + 1) % frames;
            }
        }
        clock.finished = playback.once && clock.frame + 1 == frames;
    }
    if clock.finished && sprite.resource_id == "install/gbs/gbu12.flc" {
        ui.runtime.tracking_transformed = true;
    }
    ui.runtime
        .animations
        .insert(sprite.id.clone(), clock.clone());
    true
}

pub(super) fn idle_finished_before_draw(
    state: &Value,
    ui: &PresentationState,
    index: usize,
) -> bool {
    ui.runtime
        .tracking_idle_finished_before_draw
        .is_some_and(|(i, sprite)| {
            idle(state) == Some((i, sprite)) && (index == i || sprite == 8 && index == i + 1)
        })
}

pub(super) fn idle_finished(state: &Value, ui: &PresentationState, index: usize) -> bool {
    let Some((i, sprite)) = idle(state) else {
        return false;
    };
    if index != i {
        return false;
    }
    let resource = format!("install/{}", TrackingGame::SPRITES[usize::from(sprite)]);
    ui.runtime
        .tracking_actor_clocks
        .get(&format!("{i}:{resource}"))
        .is_some_and(|clock| clock.finished)
        || ui
            .runtime
            .animations
            .get(&format!("tracking-object-{i}"))
            .is_some_and(|clock| clock.resource == resource && clock.finished)
}
