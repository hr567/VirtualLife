//! The three buffers owned by original caller 00423780 outlive individual cues.
use super::*;

pub(crate) fn payroll_audio_identities() -> [(&'static str, &'static str); 3] {
    [
        ("payroll-levelup", "install/wav/levelup.wav"),
        ("payroll-demotion-sound", "install/wav/life_low.wav"),
        ("payroll-sound", "install/wav/money.wav"),
    ]
}
fn phase(cue: &NativeCue) -> Option<u8> {
    match cue.kind.as_str() {
        "payroll" => cue.data["mode"]
            .as_u64()
            .filter(|mode| *mode <= 2)
            .map(|mode| mode as u8),
        "mastered" => Some(3),
        _ => None,
    }
}
fn owner(cue: &NativeCue) -> u64 {
    cue.data["payrollOwner"].as_u64().unwrap_or(cue.serial)
}
fn buffer(cue: &NativeCue) -> PayrollBufferAudio {
    PayrollBufferAudio {
        position_ms: cue.elapsed_ms,
        finished: false,
        model_position_ms: cue.elapsed_ms,
        serial: cue.serial,
    }
}
fn initial(cue: &NativeCue, phase: u8) -> PayrollAudio {
    PayrollAudio {
        owner_serial: owner(cue),
        cue_serial: cue.serial,
        phase,
        levelup: matches!(phase, 1 | 3).then(|| buffer(cue)),
        demotion: (phase == 2).then(|| buffer(cue)),
        money: (phase == 0).then(|| buffer(cue)),
    }
}
fn duration(c: &SceneContent<'_>, index: usize) -> u64 {
    let resource = payroll_audio_identities()[index].1;
    c.manifest["_audioDurations"][resource]
        .as_u64()
        // Original PCM lengths, rounded as the existing device decoder does.
        // These also keep headless composition independent of asset loading.
        .unwrap_or([1738, 1371, 2219][index])
}
fn active(phase: u8, index: usize) -> bool {
    match index {
        0 => matches!(phase, 1 | 3),
        1 => matches!(phase, 2 | 0),
        _ => phase == 0,
    }
}

/// Initialize before applying dt. Historical saves retain the current cue's
/// elapsed offset once; missing pre-salary device history cannot be recovered.
pub(super) fn prepare(c: &SceneContent<'_>, ui: &mut PresentationState) {
    let Some(sequence) = ui.runtime.sequence.as_mut() else {
        ui.runtime.payroll_audio = None;
        return;
    };
    let Some(cue) = sequence.cues.front().filter(|cue| phase(cue).is_some()) else {
        ui.runtime.payroll_audio = None;
        return;
    };
    if cue.data["payrollOwner"].as_u64().is_none() {
        // Associate only the remaining stages of this legacy payday, never a
        // second adjacent salary. No missing earlier buffer is invented.
        let serial = cue.serial;
        let mut previous = phase(cue).unwrap();
        for (index, cue) in sequence.cues.iter_mut().enumerate() {
            let Some(next) = phase(cue) else {
                break;
            };
            if index > 0 && !(matches!(previous, 1 | 2) && next == 0 || previous == 0 && next == 3)
            {
                break;
            }
            if cue.data["payrollOwner"].as_u64().is_some() {
                break;
            }
            cue.data["payrollOwner"] = json!(serial);
            previous = next;
        }
    }
    let cue = sequence.cues.front().unwrap();
    let next_phase = phase(cue).unwrap();
    let Some(state) = ui
        .runtime
        .payroll_audio
        .as_mut()
        .filter(|state| state.owner_serial == owner(cue))
    else {
        ui.runtime.payroll_audio = Some(initial(cue, next_phase));
        return;
    };
    if state.cue_serial == cue.serial {
        return;
    }
    // Native Stop retains L's cursor across salary. D is not stopped here:
    // 00423A4B actually addresses L, so D remains active until group Release.
    if next_phase == 0 {
        state.money = Some(buffer(cue));
    } else if next_phase == 3 {
        let level = state.levelup.get_or_insert_with(|| buffer(cue));
        let model_finished = level.model_position_ms >= duration(c, 0);
        // A naturally completed episode may replay only at this explicit Play.
        // This zero-origin behavior is a documented compatibility model; it is
        // not a measurement of original Win9x device output.
        if if ui.runtime.device_audio {
            level.finished
        } else {
            model_finished
        } {
            level.serial = cue.serial;
        }
        if level.finished {
            level.position_ms = 0;
            level.finished = false;
        }
        if model_finished {
            level.model_position_ms = 0;
        }
    }
    state.cue_serial = cue.serial;
    state.phase = next_phase;
}

pub(super) fn advance(c: &SceneContent<'_>, ui: &mut PresentationState, dt: u32) {
    prepare(c, ui);
    if !ui
        .runtime
        .sequence
        .as_ref()
        .and_then(|q| q.cues.front())
        .is_some_and(|cue| cue.started)
    {
        return;
    }
    let Some(state) = ui.runtime.payroll_audio.as_mut() else {
        return;
    };
    for (index, audio) in [&mut state.levelup, &mut state.demotion, &mut state.money]
        .into_iter()
        .enumerate()
    {
        if !active(state.phase, index) {
            continue;
        }
        if let Some(audio) = audio {
            audio.model_position_ms = audio
                .model_position_ms
                .saturating_add(u64::from(dt))
                .min(duration(c, index));
        }
    }
}

pub(super) fn compose(
    f: &mut SceneFrame,
    c: &SceneContent<'_>,
    ui: &PresentationState,
    cue: &NativeCue,
) {
    let Some(current_phase) = phase(cue) else {
        return;
    };
    let fallback;
    let state = if let Some(state) = ui.runtime.payroll_audio.as_ref().filter(|state| {
        state.owner_serial == owner(cue)
            && state.cue_serial == cue.serial
            && state.phase == current_phase
    }) {
        state
    } else {
        fallback = initial(cue, current_phase);
        &fallback
    };
    for (index, ((id, resource), audio)) in payroll_audio_identities()
        .into_iter()
        .zip([
            state.levelup.as_ref(),
            state.demotion.as_ref(),
            state.money.as_ref(),
        ])
        .enumerate()
    {
        let Some(audio) = audio else {
            continue;
        };
        if index == 2 && current_phase != 0 {
            continue;
        }
        let position = if ui.runtime.device_audio {
            audio.position_ms
        } else {
            audio.model_position_ms
        };
        let finished = if ui.runtime.device_audio {
            audio.finished
        } else {
            position >= duration(c, index)
        };
        if finished {
            continue;
        }
        sound(f, id, resource, false, audio.serial);
        let sound = f.sounds.last_mut().unwrap();
        sound.position_ms = Some(position);
        sound.preserve_cursor = true;
        sound.paused = !active(current_phase, index);
    }
}

pub(super) fn valid(ui: &PresentationState) -> bool {
    // Validate queued ownership even before the first buffer has been created.
    // A forged future cue must not reuse a group for an impossible new Play.
    let mut previous: Option<(u64, u64, u8, bool)> = None;
    let mut seen = std::collections::BTreeSet::new();
    if let Some(sequence) = &ui.runtime.sequence {
        for (index, cue) in sequence.cues.iter().enumerate() {
            let Some(value) = cue.data.get("payrollOwner") else {
                previous = None;
                continue;
            };
            let (Some(owner), Some(current_phase)) = (value.as_u64(), phase(cue)) else {
                return false;
            };
            if owner > cue.serial {
                return false;
            }
            let mut demotion =
                current_phase == 2
                    || ui.runtime.payroll_audio.as_ref().is_some_and(|state| {
                        state.owner_serial == owner && state.demotion.is_some()
                    });
            if let Some((_, prior_serial, prior_phase, prior_demotion)) =
                previous.filter(|previous| previous.0 == owner)
            {
                if cue.serial <= prior_serial
                    || !(matches!(prior_phase, 1 | 2) && current_phase == 0
                        || prior_phase == 0 && current_phase == 3 && !prior_demotion)
                {
                    return false;
                }
                demotion |= prior_demotion;
            } else if !seen.insert(owner) || index > 0 && owner != cue.serial {
                // Only the current front may have an already consumed prefix.
                // A later explicit group cannot alias an untagged legacy cue.
                return false;
            }
            previous = Some((owner, cue.serial, current_phase, demotion));
        }
    }
    let Some(state) = &ui.runtime.payroll_audio else {
        return true;
    };
    let Some(cue) = ui.runtime.sequence.as_ref().and_then(|q| q.cues.front()) else {
        return false;
    };
    if phase(cue) != Some(state.phase)
        || state.cue_serial != cue.serial
        || cue.data["payrollOwner"].as_u64() != Some(state.owner_serial)
        || state.owner_serial > state.cue_serial
    {
        return false;
    }
    let shape = match state.phase {
        1 => {
            state
                .levelup
                .as_ref()
                .is_some_and(|audio| audio.serial == cue.serial)
                && state.demotion.is_none()
                && state.money.is_none()
        }
        2 => {
            state
                .demotion
                .as_ref()
                .is_some_and(|audio| audio.serial == cue.serial)
                && state.levelup.is_none()
                && state.money.is_none()
        }
        0 => {
            state
                .money
                .as_ref()
                .is_some_and(|audio| audio.serial == cue.serial)
                && !(state.levelup.is_some() && state.demotion.is_some())
        }
        3 => state.levelup.is_some() && state.demotion.is_none(),
        _ => false,
    };
    shape
        && [
            state.levelup.as_ref(),
            state.demotion.as_ref(),
            state.money.as_ref(),
        ]
        .into_iter()
        .flatten()
        .all(|audio| {
            audio.position_ms <= 604_800_000
                && audio.model_position_ms <= 604_800_000
                && (state.owner_serial..=state.cue_serial).contains(&audio.serial)
        })
}
