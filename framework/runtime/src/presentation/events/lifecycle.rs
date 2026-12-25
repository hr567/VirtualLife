use super::*;

pub fn advance_scene(scene: &Value, ui: &mut PresentationState, dt: u32) {
    let key = format!(
        "{}:{}:{}",
        s(scene, "/patternResource"),
        n(scene, "/patternScrollMode"),
        n(scene, "/patternSerial")
    );
    let p = &mut ui.runtime.pattern;
    if !p.key.is_empty() {
        p.elapsed = p.elapsed.saturating_add(u64::from(dt));
    }
    if p.key != key {
        *p = PatternAnimationState {
            key,
            elapsed: p.elapsed,
            direction: p.direction,
            ..Default::default()
        };
    }
    if p.elapsed > 250 {
        p.elapsed = 0;
        let mode = n(scene, "/patternScrollMode");
        if mode == 3 || mode == 4 {
            p.x -= if mode == 4 { p.direction } else { 1 };
        }
        if mode == 1 || mode == 4 {
            p.y += 1
        } else if mode == 2 || mode == 3 {
            p.y -= 1;
        }
        if p.x < 0 {
            p.x = 640;
        } else if p.x > 640 {
            p.x = 0;
        }
        if p.y < 0 {
            p.y = 480;
        } else if p.y > 480 {
            p.y = 0;
        }
        p.counter = (p.counter + 1) % 3;
        if p.counter == 0 && mode == 4 {
            p.direction *= -1;
        }
    }
    let key = format!(
        "{}:{}:{}",
        s(scene, "/backgroundResource"),
        n(scene, "/backgroundMode"),
        n(scene, "/backgroundSerial")
    );
    let bg = &mut ui.runtime.background;
    if bg.key != key {
        *bg = BackgroundAnimationState {
            key,
            started: true,
            ..Default::default()
        };
    } else if bg.started {
        bg.frame = bg.frame.saturating_add(1);
    } else {
        bg.started = true;
    }
}

pub(super) fn movie_rules(c: &SceneContent<'_>) -> Value {
    let mut rules = c.rules["epilogue"].clone();
    rules["subtitles"] = json!([
        data()["prologue"]["subtitles"],
        data()["prologue"]["subtitles"]
    ]);
    rules["narration"] = json!([
        data()["prologue"]["narration"],
        data()["prologue"]["narration"]
    ]);
    rules
}
pub fn update(c: &SceneContent<'_>, ui: &mut PresentationState, dt: u32) {
    migrate_motion(ui);
    ui.runtime
        .map
        .last_draw_clock
        .get_or_insert(ui.runtime.map.clock);
    ui.runtime.map.clock = ui.runtime.map.clock.saturating_add(u64::from(dt));
    let mut elapsed = dt;
    // Zero-duration markers and completed steps hand off in order, without an
    // extra displayed frame or giving the next step the previous one's time.
    for _ in 0..256 {
        if !update_front(c, ui, elapsed) {
            break;
        }
        elapsed = 0;
    }
}

pub(super) fn update_front(c: &SceneContent<'_>, ui: &mut PresentationState, dt: u32) -> bool {
    super::super::final_ending::prepare(c, ui);
    migrate_payroll(c, ui);
    super::super::native_terrain::prepare(c, &Value::Null, ui);
    super::super::native_payroll::advance(c, ui, dt);
    // 004159a0 saves the landed map before entering N1; 00410760 expands
    // exactly that buffer again, even after dialogue changed player stats.
    let entering = ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.cues.front())
        .filter(|cue| cue.kind == "zoom-enter" && !cue.started)
        .map(|cue| cue.data["snapshot"].clone());
    if let Some(snapshot) = entering {
        let mut frame = SceneFrame::default();
        map::compose(&mut frame, c, &snapshot, ui);
        frame.controls.clear();
        frame.tick = None;
        ui.runtime.event_map_frame = Some(frame);
    }
    let device_audio = ui.runtime.device_audio;
    let audio_disabled = ui.runtime.audio_disabled;
    let camera_anchor =
        (ui.camera != (0, 0) || b(&ui.profile, "/_cameraManual")).then_some(ui.camera);
    let Some(sequence) = &mut ui.runtime.sequence else {
        return false;
    };
    let Some(cue) = sequence.cues.front_mut() else {
        ui.runtime.sequence = None;
        return false;
    };
    // Mapping a saved ordinal is not a new native draw. Normalize before
    // taking previous_frame, without changing either clock or audio owner.
    prepare_submission(cue);
    let first = !cue.started;
    if device_audio && cue.audio.is_none() && audio_identity(cue).is_some() {
        let position_ms = if matches!(cue.kind.as_str(), "light-enter" | "light-leave") {
            super::super::native_interstitial::light_audio_position(cue)
        } else {
            cue.elapsed_ms
        };
        cue.audio = Some(NativeCueAudio {
            position_ms,
            finished: false,
        });
    }
    let previous_frame = cue.frame;
    cue.started = true;
    if !first {
        cue.elapsed_ms = cue.elapsed_ms.saturating_add(u64::from(dt));
    }
    let mut done = false;
    match cue.kind.as_str() {
        "final-battle-ending" => done = super::super::final_ending::advance(cue, first),
        super::super::competition::ARRIVAL_MAP => done = b(&cue.data, "/submitted"),
        // Its render submission releases this cue, including on a frozen test clock.
        super::super::competition::OPENING_END
        | super::super::competition::PODIUM_END
        | super::super::competition::QUIZ_INTRO_END
        | super::super::competition::QUIZ_ROUND
        | super::super::competition::QUIZ_EXIT_CURSOR
        | super::super::competition::RETURN_MAP
        | super::super::competition::CLEAR_RETURN
        | super::super::competition::CLEAR_RANK_ENTRY => {}
        "battle-frame"
        | "battle-help-frame"
        | "competition-award-frame"
        | "firebee-gameplay-frame"
        | "minigame-reward-frame"
        | "hammer-loss-frame"
        | "fire-loss-frame"
        | "ending-movie-clear"
        | "allocation-return" => done = !first,
        "motion" => {
            if let Some(motion) = &mut cue.motion {
                if !first {
                    motion.cursor += 1;
                }
                motion.started = true;
                done = motion.cursor >= motion.frames.len();
            } else {
                done = true;
            }
        }
        "low-hp-warning" => done = true,
        "background" | "portraits" => {
            if !first {
                cue.frame += 1;
            }
            done = cue.frame >= n(&cue.data, "/frames") as u32;
        }
        "birthday" | "lifeNotice" => done = cue.elapsed_ms > 3000,
        "health-recovery" => done = cue.elapsed_ms >= 850,
        "travel-flight" => done = cue.elapsed_ms >= 1900,
        "payroll-return" | "skill-award" | "mission-multiplier" => {}
        "payroll" | "mastered" => {
            cue.data["stepMs"] = json!(
                cue.data["stepMs"]
                    .as_u64()
                    .unwrap_or(0)
                    .saturating_add(if first { 0 } else { u64::from(dt) })
            );
            let steps = a(&cue.data, "/steps");
            if cue.data["stepMs"].as_u64().unwrap_or(0)
                >= steps
                    .get(cue.frame as usize)
                    .and_then(|v| v["delayMs"].as_u64())
                    .unwrap_or(0)
                && !first
            {
                cue.frame += 1;
                cue.data["stepMs"] = json!(0);
            }
            if cue.kind == "payroll" && n(&cue.data, "/mode") == 2 {
                let step = &cue.data["steps"][cue.frame as usize];
                if s(step, "/kind") == "bounce"
                    && let Some(frame) = step["sprite"]["frame"].as_u64()
                {
                    let moved = cue.data["bounceSampleMs"]
                        .as_u64()
                        .is_some_and(|last| cue.elapsed_ms > last);
                    // The first sample initializes the timer. Each later millisecond edge decodes once.
                    cue.data["bounceActorFrame"] = json!((frame + u64::from(moved)) % 16);
                    cue.data["bounceSampleMs"] = json!(cue.elapsed_ms);
                }
            }
            done = cue.frame as usize >= a(&cue.data, "/steps").len();
        }
        "opening" => {
            done = cue.elapsed_ms
                >= data()["prologue"]["openingMetadata"]["durationMs"]
                    .as_u64()
                    .unwrap()
        }
        "prologue" => {
            let duration = data()["prologue"]["movieMetadata"]["durationMs"]
                .as_u64()
                .unwrap();
            if cue.elapsed_ms >= duration {
                let rules: virtual_life_core::epilogue::EpilogueRules =
                    serde_json::from_value(movie_rules(c)).unwrap();
                if cue.data["movie"].is_null() {
                    cue.data["movie"] = serde_json::to_value(
                        virtual_life_core::epilogue::EndingMovie::new(false, &rules),
                    )
                    .unwrap();
                } else {
                    let mut movie: virtual_life_core::epilogue::EndingMovie =
                        serde_json::from_value(cue.data["movie"].clone()).unwrap();
                    movie.tick(dt, &rules);
                    // Mode 0 also plays AOPEN03 after the caption loop.
                    done = movie.phase == virtual_life_core::epilogue::MoviePhase::Finished;
                    cue.data["movie"] = serde_json::to_value(movie).unwrap();
                }
            }
        }
        "career-transformation" => done = super::super::native_transformation::update(cue),
        "level-change" | "spirit-appear" | "spirit-die-help" | "spirit-leave" => {
            let voice_finished = if audio_disabled {
                Some(true)
            } else if device_audio {
                Some(cue.audio.as_ref().is_some_and(|audio| audio.finished))
            } else {
                None
            };
            done = super::super::native_map_events::update_with_audio(c, cue, dt, voice_finished)
        }
        _ => done = super::super::native_interstitial::update(cue, dt),
    }
    let final_cleanup = done && cue.kind == "final-battle-ending";
    let event_scene_finished = done && matches!(cue.kind.as_str(), "background" | "portraits");
    let scene = cue.scene.clone();
    let submitted_frame = if first
        && matches!(
            cue.kind.as_str(),
            "battle-frame"
                | "battle-help-frame"
                | "firebee-gameplay-frame"
                | "minigame-reward-frame"
                | "hammer-loss-frame"
                | "fire-loss-frame"
        ) {
        Some(cue.data["snapshot"].clone())
    } else if done && cue.kind == "battle-help-frame" {
        Some(cue.data["afterSnapshot"].clone())
    } else {
        None
    };
    let terrain_route = if done && cue.data["terrainRoute"]["plannedTiles"].is_array() {
        cue.motion
            .as_ref()
            .map(|motion| (motion.snapshot.clone(), cue.data["terrainRoute"].clone()))
    } else {
        None
    };
    let low_hp = (cue.kind == "low-hp-warning").then_some(cue.serial);
    let motion_sound = if !done {
        cue.motion.as_ref().and_then(|motion| {
            motion
                .frames
                .get(motion.cursor)?
                .die
                .as_ref()
                .and_then(|(_, frame)| match frame {
                    30 => Some(("map-dice-launch", "install/wav/play.wav", cue.serial)),
                    46 => Some(("map-dice-hit", "install/wav/hit.wav", cue.serial)),
                    _ => None,
                })
        })
    } else {
        None
    };
    let map_snapshot = (!done)
        .then(|| {
            map_redraw(
                c,
                cue,
                &sequence.snapshot,
                first || cue.frame != previous_frame,
                camera_anchor,
            )
        })
        .flatten();
    if done {
        if let Some(anchor) = camera_anchor
            && let Some(motion) = &cue.motion
            && let Some(pose) = motion.frames.last().filter(|pose| pose.walking)
            && let Some(camera) = map::motion_camera(c, motion, pose, anchor)
        {
            ui.camera = camera;
            ui.profile["_cameraManual"] = json!(true);
        }
        if cue.kind == "spirit-die-help" {
            ui.runtime.spirit_audio = None;
        }
        if cue.kind == "battle-frame" {
            // Native cleanup destroys the combat buffers before entering the
            // following event, including when that event owns another cue.
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("battle-"));
        }
        if cue.kind == "competition-award-frame" && b(&cue.data, "/completed") {
            // Release module-owned tails before any following blocking map
            // cue. Rank-only legacy states can also leave the competition.
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("competition-"));
        }
        if cue.kind == "firebee-gameplay-frame" && b(&cue.data, "/completed") {
            // 00446C4A submits the last gameplay frame before 00446CDB
            // releases the module's buffers, including zero-score boss exits.
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("firebee-"));
        }
        if cue.kind == "minigame-reward-frame" {
            // Match the normal module handoff, after its final submission and
            // before any queued VM transition can start another sound owner.
            ui.runtime
                .one_shots
                .retain(|sound| sound.id == "map-low-hp");
        }
        if cue.kind == "hammer-loss-frame" {
            ui.runtime
                .one_shots
                .retain(|sound| !sound.id.starts_with("hammer-"));
        }
        if cue.kind == "fire-loss-frame" {
            ui.runtime
                .one_shots
                .retain(|sound| !sound.resource_id.starts_with("install/fire/"));
        }
        if cue.kind == "zoom-leave" {
            ui.runtime.event_map_frame = None;
        }
        sequence.cues.pop_front();
        if sequence.cues.is_empty() {
            ui.runtime.sequence = None;
        }
    }
    if let Some(snapshot) = map_snapshot {
        super::super::clocks::update_map(c, &snapshot, ui, 0);
    }
    if let Some(snapshot) = submitted_frame {
        super::super::clocks::accept_submitted_frame(c, &snapshot, ui);
    }
    if let Some((snapshot, route)) = terrain_route {
        super::super::native_terrain::request_route(c, &snapshot, &route, ui);
    }
    if let Some((id, resource, serial)) = motion_sound {
        super::super::clocks::queue_sound(ui, id, resource, serial);
    }
    if let Some(serial) = low_hp {
        super::super::clocks::queue_sound(ui, "map-low-hp", "install/wav/life_low.wav", serial);
    }
    if event_scene_finished {
        // Only the next visible cue or dialogue draws the background. Its
        // update runs with zero delta, so keep this refresh's scroll time.
        let pattern = &mut ui.runtime.pattern;
        pattern.elapsed = pattern.elapsed.saturating_add(u64::from(dt));
    } else {
        advance_scene(&scene, ui, dt);
    }
    if final_cleanup {
        super::super::final_ending::cleanup(ui);
    }
    done
}

pub(super) fn same_payday_actor(before: &Value, after: &Value) -> bool {
    [
        "/mapId",
        "/tileId",
        "/player/sex",
        "/life/stage",
        "/life/profession",
    ]
    .into_iter()
    .all(|path| before.pointer(path) == after.pointer(path))
}

pub(super) fn map_redraw(
    c: &SceneContent<'_>,
    cue: &NativeCue,
    legacy_snapshot: &Value,
    new_frame: bool,
    camera_anchor: Option<(i32, i32)>,
) -> Option<Value> {
    if let Some(motion) = &cue.motion {
        let pose = motion.frames.get(motion.cursor)?;
        let mut snapshot = motion.snapshot.clone();
        map::apply_motion_pose(&mut snapshot, motion, pose);
        if let Some(camera) =
            camera_anchor.and_then(|anchor| map::motion_camera(c, motion, pose, anchor))
        {
            snapshot["_motionCamera"] = json!(camera);
        }
        return Some(snapshot);
    }
    let redraw = match cue.kind.as_str() {
        "birthday"
        | "lifeNotice"
        | "mission-paper"
        | super::super::native_interstitial::NEW_GAME_GUIDE => true,
        super::super::native_interstitial::NEW_GAME_MAP => new_frame,
        "payroll-return" => new_frame,
        "mission-open" | "mission-close" => new_frame,
        // The opening and postfall panels redraw the map. The counter's two
        // consecutive waits retain one front buffer, as does every bounce.
        "payroll" => {
            new_frame
                && payroll_held_counter(cue).is_none()
                && s(&cue.data["steps"][cue.frame as usize], "/kind") != "bounce"
        }
        "mastered" => new_frame && (cue.frame as usize + 1) < a(&cue.data, "/steps").len(),
        "level-change" => new_frame && cue.frame < 24,
        "spirit-appear" => new_frame && super::super::native_map_events::redraws_map(cue),
        "spirit-die-help" => new_frame && cue.frame < 11,
        "spirit-leave" => new_frame && cue.frame > 0,
        _ => false,
    };
    redraw.then(|| {
        let mut snapshot = context(
            if cue.data["snapshot"].is_object() {
                &cue.data["snapshot"]
            } else {
                legacy_snapshot
            },
            &Value::Null,
        );
        if matches!(cue.kind.as_str(), "spirit-appear" | "spirit-leave") {
            snapshot["_skipAttachedSpirit"] = json!(true);
        }
        snapshot
    })
}

pub(super) fn skip(f: &mut SceneFrame, label: &str, all_keys: bool) {
    control(
        f,
        "native-presentation-continue",
        label,
        Rect::new(0, 0, 640, 480),
        Action::Ui(UiAction::AdvancePresentation),
        if all_keys {
            &["Enter", "Space", "Escape"]
        } else {
            &["Escape:up"]
        },
    );
    if !all_keys {
        f.controls.last_mut().unwrap().bounds = Rect::new(0, 0, 0, 0);
    }
}

pub(super) fn has_mission_multiplier(effect: &Value) -> bool {
    b(effect, "/success")
        && b(effect, "/effects/amplifiedPositiveReward")
        && n(effect, "/multiplier") > 1
}

pub(super) fn positioned_sound(
    f: &mut SceneFrame,
    id: &str,
    path: &str,
    time: u64,
    looped: bool,
    serial: u64,
) {
    sound(f, id, path, looped, serial);
    f.sounds.last_mut().unwrap().position_ms = Some(time);
}
pub(super) fn original_text(
    f: &mut SceneFrame,
    id: &str,
    value: impl ToString,
    x: i32,
    y: i32,
    palette: &str,
) {
    text(
        f,
        id,
        value.to_string(),
        Rect::new(x, y, 300, 16),
        [0, 0, 0, 255],
    );
    let t = f.texts.last_mut().unwrap();
    t.font = TextFont::Original;
    // 00424210 writes on the panel before 00423B70 draws the overlying art.
    t.z = 221;
    t.palette = Some(palette.into());
    t.palette_index = Some(0);
}
