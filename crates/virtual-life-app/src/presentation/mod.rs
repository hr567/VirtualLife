//! Original scene composition. All positions are logical original pixels.
use crate::scene::*;
use serde_json::{Value, json};
mod battle;
mod clocks;
mod competition;
mod ending;
mod final_ending;
mod events;
mod map;
mod minigames;
mod n1_palette;
mod native_allocation;
mod native_fortune;
mod native_housing;
mod native_interstitial;
mod native_map_events;
mod native_overview;
mod native_panels;
mod native_payroll;
mod native_school;
mod native_shell;
mod native_terrain;
mod native_transformation;
mod native_tracking;
mod panels;
mod preload;
mod shell;
#[cfg(feature = "web-client")]
pub(crate) use native_housing::{housing_selection_active, poll_housing_selection};
pub(crate) use native_housing::{poll_housing_preview, submit_housing_palette_writes};
pub(crate) use competition::{BEAUTY_PODIUM_END_SUBMISSION, CLEAR_RANK_ENTRY_SUBMISSION, CLEAR_RETURN_SUBMISSION, MONEY_END_SUBMISSION, OPENING_END_SUBMISSION, QUIZ_EXIT_SUBMISSION, QUIZ_SUBMISSION, RANK_END_SUBMISSION, RETURN_MAP_SUBMISSION, RUNNING_PODIUM_END_SUBMISSION,
    choose_answer, finish_terminal_frame, mark_competition_frame_submitted, poll_arrival_map, prepare_arrival_pointer,
    submit_answer};
#[cfg(feature = "web-client")]
pub(crate) use competition::{polls_return_mouse, selected_answer};
#[cfg(test)]
mod tests;
#[cfg(test)]
mod native_event_audio_tests;
#[cfg(test)]
mod light_audio_tests;
#[cfg(test)]
mod career_audio_tests;
#[cfg(test)]
mod payroll_audio_tests;
#[cfg(test)]
mod payroll_visual_tests;
#[cfg(test)]
mod payroll_capture_tests;
#[cfg(test)]
mod spirit_level_audio_tests;
#[cfg(test)]
mod interstitial_boundaries_tests;
#[cfg(test)]
mod competition_award_tests;
#[cfg(test)]
mod firebee_terminal_tests;
#[cfg(test)]
mod firebee_terminal_restore_tests;
#[cfg(test)]
mod final_terminal_tests;
#[cfg(test)]
mod minigame_reward_terminal_tests;
#[cfg(test)]
mod hammer_lifecycle_tests;
#[cfg(test)]
mod native_result_animation_tests;
#[cfg(test)]
mod fist_retained_draws_tests;
pub use clocks::accept_response;
pub(crate) use shell::profile_button_action;
pub(crate) use clocks::update_options_back;
pub(crate) use panels::{
    inventory_departure_frame, refresh_inventory_animations, relationship_offer_at,
    restore_inventory_after_confirmation, restore_inventory_confirmation, submit_relationship_return,
};
#[cfg(feature = "web-client")]
pub(crate) use panels::relationship_offer_release_at;
pub(crate) use events::valid_sequence;
pub(crate) use events::{PAYROLL_LANDED_MAP, PAYROLL_PASSED_MAP, finish_payroll_return, reward_confirmation_active};
pub(crate) use final_ending::capture as capture_final_front;
#[cfg(any(feature = "web-client", test))]
pub(crate) use events::audio_identity as native_cue_audio_identity;
#[cfg(feature = "web-client")]
pub(crate) use map::sample_motion_hud;
#[cfg(any(feature = "web-client", test))]
pub(crate) use native_map_events::spirit_audio_identities;
#[cfg(feature = "web-client")]
pub(crate) use native_payroll::payroll_audio_identities;
pub(crate) use minigames::prepare_spirit_slot_palette;
pub(crate) use native_map_events::prepare_spirit_audio;
pub use events::{advance as advance_sequence, blocking as sequence_active, start_movie};
pub use native_interstitial::{start_mission_letter, start_native_load};
pub(crate) use native_interstitial::{MISSION_MAP_RETURN, MISSION_PAPER_END, defer_map_entry_light,
    finish_mission_submission, mission_input_phase, finish_new_game_guide_submission,
    new_game_guide_active, NEW_GAME_GUIDE_END, NEW_GAME_MAP_FRONT};
pub(crate) use native_panels::{
    accept_stat_shop_rejection, begin_stat_shop_growth, completed_stat_shop_growth,
    finish_native_panel_submission, retain_stat_shop_description, take_native_panel_exit,
};
#[cfg(feature = "web-client")]
pub(crate) use native_panels::{equipment_keyboard_exit, purchase_description_release, request_stat_shop_exit};
pub(crate) use map::travel_departure_camera;
pub(crate) use native_allocation::{
    adjust_allocation, finish_allocation_submission, stage_allocation_confirmation,
    take_allocation_confirmation,
};
#[cfg(feature = "web-client")]
pub(crate) use map::{event_choice_selection, event_choice_value, n1_choice_options};
pub(crate) use native_terrain::prepare as prepare_map_surfaces;
pub(crate) fn motion(ui: &PresentationState) -> Option<&MotionSequence> {
    ui.runtime.motion.as_ref().or_else(|| {
        ui.runtime.sequence.as_ref()?.cues.front()?.motion.as_ref()
    })
}
pub(crate) fn motion_active(ui: &PresentationState) -> bool {
    motion(ui).is_some()
}
fn native_result(snapshot: &Value, ui: &PresentationState) -> bool {
    native_fortune::owns_result(snapshot, ui) || native_school::owns_result(snapshot, ui)
}
pub(crate) fn elapse_map_fps_sample(ui: &mut PresentationState, elapsed_ms: u32) {
    ui.profile["_fpsTime"] = json!(
        ui.profile["_fpsTime"].as_u64().unwrap_or(0).saturating_add(u64::from(elapsed_ms))
    );
}

pub(crate) const MAP_FPS_PROFILE_KEYS: [&str; 4] = ["_showFps", "_fps", "_fpsFrames", "_fpsTime"];

pub(crate) fn prime_native_map_fps(ui: &mut PresentationState) {
    if ui.profile["_fps"].is_null() && ui.profile["_fpsFrames"].is_null() {
        // The EXE starts with a zero window origin against an already running
        // system clock. Its first ordinary map redraw can publish immediately.
        ui.profile["_fpsTime"] = json!(ui.profile["_fpsTime"].as_u64().unwrap_or(0).max(1000));
    }
}

pub(crate) fn sample_map_fps(profile: &mut Value) {
    let frames = n(profile, "/_fpsFrames").max(0) + 1;
    if profile["_fpsTime"].as_u64().unwrap_or(0) >= 1000 {
        profile["_fps"] = json!(frames);
        profile["_fpsFrames"] = json!(0);
        profile["_fpsTime"] = json!(0);
    } else {
        profile["_fpsFrames"] = json!(frames);
    }
}

pub(crate) fn map_fps_visible(ui: &PresentationState) -> bool {
    ui.runtime.map_fps_toggle
        .filter(|toggle| toggle.through_frame.is_none_or(|frame| ui.runtime.frame_number <= frame))
        .map_or_else(|| b(&ui.profile, "/_showFps"), |toggle| toggle.previous)
}

pub(crate) use map::paint_map_fps;

pub(crate) fn reset_overview_clock(ui: &mut PresentationState) {
    ui.runtime.overview_elapsed = 0;
    ui.runtime.overview_frame = 0;
    ui.runtime.overview_color = 0;
    ui.runtime.overview_first = true;
    ui.runtime.overview_pending_color = None;
}

pub(crate) fn finish_overview_submission(ui: &mut PresentationState) {
    if ui.screen == Screen::MapOverview && ui.runtime.overview_first {
        // 00402D11 first draws border colour zero. The marker also starts at
        // frame zero, even if acquiring the terrain took more than 100ms.
        ui.runtime.overview_first = false;
        ui.runtime.overview_pending_color = Some(1);
    }
}

pub(crate) use native_shell::update_hidden_status_cursor;

pub fn update_presentation(
    c: &SceneContent<'_>,
    snapshot: &Value,
    ui: &mut PresentationState,
    elapsed_ms: u32,
) {
    events::migrate_motion(ui);
    native_terrain::prepare(c, snapshot, ui);
    native_map_events::advance_spirit_audio(c, snapshot, ui, elapsed_ms);
    ui.runtime.frame_number += 1;
    elapse_map_fps_sample(ui, elapsed_ms);
    if events::blocking(ui)
        && (motion_active(ui) || !native_result(snapshot, ui))
        && matches!(ui.screen, Screen::Game | Screen::Menu)
    {
        preload::update(c, snapshot, ui);
        clocks::advance_one_shots(c, ui, elapsed_ms);
        events::update(c, ui, elapsed_ms);
        if events::blocking(ui) {
            clocks::update_animations(c, snapshot, ui, elapsed_ms);
        } else {
            clocks::update_presentation(c, snapshot, ui, 0);
        }
        native_map_events::prepare_spirit_audio(snapshot, ui);
        return;
    }
    native_panels::update(c, snapshot, ui, elapsed_ms);
    native_housing::update(c, snapshot, ui, elapsed_ms);
    native_fortune::update(c, snapshot, ui, elapsed_ms);
    native_school::update(c, snapshot, ui, elapsed_ms);
    native_allocation::update(c, snapshot, ui, elapsed_ms);
    battle::update(c, snapshot, ui, elapsed_ms);
    clocks::update_presentation(c, snapshot, ui, elapsed_ms);
    native_map_events::prepare_spirit_audio(snapshot, ui);
}

pub fn compose(content: &SceneContent<'_>, snapshot: &Value, ui: &PresentationState) -> SceneFrame {
    if let Some(mut frame) = final_ending::compose(ui) {
        // These are already resolved front/back surfaces, including the old
        // cursor and hover. Live pointer/animation composition cannot alter them.
        frame.sounds.extend(ui.runtime.one_shots.iter().cloned().map(|mut sound| {
            sound.preserve_cursor = true;
            sound
        }));
        return frame;
    }
    let mut frame = compose_inner(content, snapshot, ui);
    if let Some((id, first_front)) = map::n1_indicator(snapshot)
        && frame.sprites.iter().any(|sprite| sprite.id == id)
    {
        frame.hold_while_loading = true;
        if !ui.runtime.animations.contains_key(id) {
            frame.submission = Some(first_front);
        }
    }
    native_shell::cursor(&mut frame, content, snapshot, ui);
    native_shell::name_dialog(&mut frame, ui);
    native_shell::surfaces(&mut frame, ui);
    if matches!(
        ui.screen,
        Screen::Help | Screen::MapOverview | Screen::Options
    ) || ui.screen == Screen::Saves && ui.saves.parent_return != Screen::Menu
        || ui.screen == Screen::Game
            && ["status", "inventory"].contains(&s(snapshot, "/pending/kind"))
    {
        if !frame.sounds.iter().any(|sound| sound.id == "map-music") {
            map::music(&mut frame, content, snapshot);
        }
    }
    for sp in &mut frame.sprites {
        let (cursor_x, cursor_y) = if matches!(frame.submission, Some(QUIZ_SUBMISSION | QUIZ_EXIT_SUBMISSION)) {
            (sp.x, sp.y)
        } else {
            ui.pointer
        };
        if sp.id.ends_with("cursor") && sp.id != "relationship-answer-cursor"
            && (!(0..640).contains(&cursor_x) || !(0..480).contains(&cursor_y))
        {
            sp.x = -1000;
            sp.y = -1000;
        }
        if let Some(playback) = &sp.playback {
            if let Some(clock) = ui.runtime.animations.get(&sp.id) {
                if clock.resource == sp.resource_id {
                    sp.frame = clock.frame;
                }
            } else {
                sp.frame = 0;
            }
            if playback.once {
                let frames = n(&content.media(&sp.resource_id), "/frameCount").max(1) as u32;
                sp.frame = sp.frame.min(frames - 1);
            }
        }
    }
    native_panels::submit_item_shop_result_before_exit(&mut frame, ui);
    frame.sounds.extend(ui.runtime.one_shots.iter().cloned().map(|mut sound| {
        // Native buffers outlive their trigger frame. Their saved position is
        // only an initial seek, not a clock for Rodio's prefetched sample cursor.
        // Apply this at composition so old saved one-shots get the same policy.
        sound.preserve_cursor = true;
        sound
    }));
    events::finish_map_music(&mut frame, content, snapshot, ui);
    frame
        .requests
        .push(SceneRequest::Prefetch(ui.runtime.preload_resources.clone()));
    if frame.description.is_empty() {
        frame.description = if s(snapshot, "/pending/kind") == "dialogue" {
            let body = s(snapshot, "/pending/text");
            let speaker = s(snapshot, "/pending/speaker");
            if speaker.is_empty() { body.to_owned() } else { format!("{speaker}。{body}") }
        } else {
            s(snapshot, "/message").to_owned()
        };
    }
    let before_cycle = &ui.runtime.map.dice_palette_before_cycle;
    if frame.key == "map-motion" && !before_cycle.is_empty() && *before_cycle != frame.palette_overrides {
        // The map flips with its current palette, then the palette device recolors that front.
        let mut before = frame.clone();
        before.palette_overrides.clone_from(before_cycle);
        frame.submission = Some(ui.runtime.frame_number as u32);
        frame.prior_frames.push(before);
    }
    frame
}
fn compose_inner(
    content: &SceneContent<'_>,
    snapshot: &Value,
    ui: &PresentationState,
) -> SceneFrame {
    let mut frame = SceneFrame::default();
    if ui.screen == Screen::Game {
        if let Some(motion) = motion(ui) {
            if let Some(pose) = motion.frames.get(motion.cursor) {
                let mut state = motion.snapshot.clone();
                map::apply_motion_pose(&mut state, motion, pose);
                if (ui.camera != (0, 0) || b(&ui.profile, "/_cameraManual"))
                    && let Some(camera) = map::motion_camera(content, motion, pose, ui.camera)
                {
                    state["_motionCamera"] = json!(camera);
                }
                map::compose(&mut frame, content, &state, ui);
                if pose.die.is_none() && (pose.walking || pose.actor_resource.is_some()) {
                    sound(&mut frame, "map-walking", "install/wav/gcsc01.wav", true, 0);
                }
                if let Some((resource, number)) = &pose.die {
                    let index = sprite(&mut frame, "dice-result", resource, 270, 48, 150);
                    frame.sprites[index].frame = *number;
                    frame.sprites[index].transparent = Transparency::FirstPixel;
                }
                for control in &mut frame.controls {
                    control.enabled = false;
                }
                frame.key = "map-motion".into();
                // Keep the last complete map frame until all motion layers are ready.
                frame.hold_while_loading = true;
                return frame;
            }
        }
    }
    if matches!(ui.screen, Screen::Game | Screen::Menu)
        && !native_result(snapshot, ui)
        && events::compose(&mut frame, content, ui)
    {
        return frame;
    }
    frame.key = format!(
        "{:?}:{}:{}:{}",
        ui.screen,
        s(snapshot, "/pending/kind"),
        s(snapshot, "/pending/game"),
        s(snapshot, "/pending/state/phase")
    );
    match ui.screen {
        Screen::Menu => shell::menu(&mut frame, ui),
        Screen::Profile => shell::profile(&mut frame, content, ui),
        Screen::Options => shell::options(&mut frame, content, ui),
        Screen::Saves => shell::saves(&mut frame, content, ui),
        Screen::MainOptions => native_shell::main_options(&mut frame, ui),
        Screen::Help => native_shell::help(&mut frame, content, snapshot, ui),
        Screen::ExitConfirm => native_shell::exit_confirm(&mut frame, content, ui),
        Screen::Exited => {}
        Screen::MapOverview => map::overview(&mut frame, content, snapshot, ui),
        Screen::Game => {
            if native_school::compose(&mut frame, content, snapshot, ui)
                || native_fortune::compose(&mut frame, content, snapshot, ui)
                || native_housing::compose(&mut frame, content, snapshot, ui)
                || native_panels::compose(&mut frame, content, snapshot, ui)
            {
            } else {
                match s(snapshot, "/pending/kind") {
                    "minigame" => minigames::compose(&mut frame, content, snapshot, ui),
                    "competition" => competition::compose(&mut frame, content, snapshot, ui),
                    "battle" => battle::compose(&mut frame, content, snapshot, ui),
                    "ending" => ending::compose(&mut frame, content, snapshot, ui),
                    "inventory" | "status" | "relationship" => {
                        panels::compose(&mut frame, content, snapshot, ui)
                    }
                    "dialogue" | "choice" => map::event(&mut frame, content, snapshot, ui, ui.runtime.n1_surfaces.as_ref()),
                    _ => {
                        // A map refresh must keep the submitted front while its tiles load.
                        frame.hold_while_loading = true;
                        map::compose(&mut frame, content, snapshot, ui);
                    }
                }
            }
        }
    }
    frame
}

pub(super) fn s<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}
pub(super) fn n(v: &Value, path: &str) -> i32 {
    v.pointer(path).and_then(Value::as_f64).unwrap_or(0.0) as i32
}
pub(super) fn b(v: &Value, path: &str) -> bool {
    v.pointer(path).and_then(Value::as_bool).unwrap_or(false)
}

fn palette_exit(f: &mut SceneFrame, call: u32, clears_front: bool) {
    f.palette_exit = Some(NativePaletteExit { call, clears_front });
}

pub(crate) fn native_event_dialogue(snapshot: &Value) -> bool {
    let pending = &snapshot["pending"];
    pending["kind"] == "dialogue" && pending["leftPortraitId"].is_i64()
}
pub(super) fn a<'a>(v: &'a Value, path: &str) -> &'a [Value] {
    v.pointer(path)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}
pub(super) fn game(kind: &str, action: &str, index: Option<usize>) -> Action {
    let mut v = json!({"type":kind,"action":action});
    if let Some(index) = index {
        v["index"] = json!(index)
    }
    Action::Game(v)
}
pub(super) fn sprite(
    f: &mut SceneFrame,
    id: &str,
    resource: impl Into<String>,
    x: i32,
    y: i32,
    z: i32,
) -> usize {
    let index = f.sprites.len();
    f.sprites.push(SceneSprite {
        id: id.to_owned(),
        resource_id: resource.into(),
        x,
        y,
        z,
        ..Default::default()
    });
    index
}
pub(super) fn image(f: &mut SceneFrame, id: &str, v: &Value, z: i32) -> Option<usize> {
    let resource = s(v, "/resource");
    if resource.is_empty() {
        return None;
    }
    let index = sprite(f, id, resource, n(v, "/x"), n(v, "/y"), z);
    let sp = &mut f.sprites[index];
    sp.width = v["width"].as_u64().map(|n| n as u32);
    sp.height = v["height"].as_u64().map(|n| n as u32);
    sp.transparent = match v.get("transparent") {
        Some(Value::Null) => Transparency::Opaque,
        Some(Value::String(value)) if value == "firstPixel" => Transparency::FirstPixel,
        Some(Value::Number(value)) => Transparency::Index(value.as_u64().unwrap_or(1) as u8),
        Some(Value::Bool(false)) => Transparency::Opaque,
        _ => Transparency::Index(1),
    };
    Some(index)
}
pub(super) fn animation(f: &mut SceneFrame, id: &str, v: &Value, z: i32) -> Option<usize> {
    let index = image(f, id, v, z)?;
    let sp = &mut f.sprites[index];
    sp.frame = n(v, "/frame").max(0) as u32;
    Some(index)
}
pub(super) fn control(
    f: &mut SceneFrame,
    id: &str,
    label: &str,
    rect: Rect,
    action: Action,
    keys: &[&str],
) {
    f.controls.push(SceneControl {
        id: id.to_owned(),
        label: label.to_owned(),
        bounds: rect,
        action,
        enabled: true,
        hover_when_disabled: false,
        z: 1000,
        keys: keys.iter().map(|s| (*s).to_owned()).collect(),
        on_press: None,
        on_release: None,
        on_hover: None,
        on_leave: None,
        native_mouse: true,
        native_held: false,
        touch_only: false,
        double_click_bounds: None,
        on_double_click: None,
        native_scroll: None,
    })
}
pub(super) fn text(
    f: &mut SceneFrame,
    id: &str,
    value: impl Into<String>,
    rect: Rect,
    color: [u8; 4],
) {
    f.texts.push(SceneText {
        id: id.to_owned(),
        text: value.into(),
        bounds: rect,
        color,
        z: 900,
        line_height: 16,
        font: TextFont::Gdi {
            size: 16,
            bold: false,
        },
        ..Default::default()
    })
}
pub(super) fn sound(
    f: &mut SceneFrame,
    id: &str,
    resource: impl Into<String>,
    looped: bool,
    serial: u64,
) {
    let resource = resource.into();
    if !resource.is_empty() {
        f.sounds.push(SceneSound {
            id: id.to_owned(),
            resource_id: resource,
            looped,
            restart_serial: serial,
            ..Default::default()
        })
    }
}
pub(super) fn button(
    f: &mut SceneFrame,
    id: &str,
    v: &Value,
    action: Action,
    label: &str,
    z: i32,
    ui: &PresentationState,
) {
    if let Some(sp) = button_art(f, id, v, z, ui) {
        let rect = Rect::new(sp.x, sp.y, sp.width.unwrap_or(100), sp.height.unwrap_or(25));
        control(f, id, label, rect, action, &[]);
    }
}

pub(super) fn button_art<'a>(
    f: &'a mut SceneFrame,
    id: &str,
    v: &Value,
    z: i32,
    ui: &PresentationState,
) -> Option<&'a mut SceneSprite> {
    let index = image(f, id, v, z)?;
    let sp = &mut f.sprites[index];
    sp.frame_count = Some(3);
    sp.height = Some(sp.height.unwrap_or(75) / 3);
    sp.frame = if ui.pressed.as_deref() == Some(id) {
        2
    } else if ui.hover.as_deref() == Some(id) {
        1
    } else {
        0
    };
    Some(sp)
}

#[cfg(test)]
mod fire_terminal_tests;

#[cfg(test)]
mod gas_retained_draws_tests;

#[cfg(test)]
mod fist_punch_surface_tests;

#[cfg(test)]
mod hammer_score_draws_tests;

#[cfg(test)]
mod tracking_feedback_draws_tests;

#[cfg(test)]
mod tracking_actor_draws_tests;

#[cfg(test)]
#[path = "tracking_clock_ownership_tests.rs"]
mod tracking_clock_ownership_tests;

#[cfg(test)]
#[path = "tracking_entry_iteration_tests.rs"]
mod tracking_entry_iteration_tests;
