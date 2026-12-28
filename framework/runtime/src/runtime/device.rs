//! The adapter reports device observations. The simulation owns the cursors.
use super::*;
use bevy::ecs::system::SystemParam;

#[derive(SystemParam)]
pub struct ClientClock<'w>(ResMut<'w, GameHost>);
impl ClientClock<'_> {
    pub fn graphics_style(&self) -> Option<GraphicsStyle> {
        self.0.session.as_ref().map(|_| self.0.graphics_style)
    }
    pub fn wait_for_frame(&mut self, waiting: bool) {
        if self.0.waiting_for_frame != waiting {
            self.0.waiting_for_frame = waiting;
            self.0.discard_next_frame = true;
        }
    }
    pub fn time_ms(&self) -> u64 {
        self.0.ui.time_ms
    }
}

/// Exposes playback policy and a feedback port without sharing mutable game state.
#[derive(SystemParam)]
pub struct AudioDevice<'w>(ResMut<'w, GameHost>);
impl AudioDevice<'_> {
    pub fn time_ms(&self) -> u64 {
        self.0.ui.time_ms
    }
    pub fn epoch(&self) -> u64 {
        self.0.audio_epoch
    }
    pub fn volume(&self) -> u8 {
        self.0.ui.volume
    }
    pub fn bind_clock(&mut self) {
        let host = &mut *self.0;
        host.ui.runtime.device_audio =
            !host.test_clock && host.audio_device_available != Some(false);
        host.ui.runtime.audio_disabled =
            !host.test_clock && host.audio_device_available == Some(false);
    }
    pub fn paused(&self, sound: &SceneSound, playing: bool) -> bool {
        let host = &*self.0;
        host.waiting_for_frame
            || sound.paused
            || if sound.id.starts_with("ui-") || sound.id == "map-music" {
                host.hidden
                    || host.loading
                    || host.error.is_some()
                    || host.ui.screen == Screen::Exited
                    || host.test_clock && host.frame_ms == 0
            } else if host.loading
                && !host.test_clock
                && playing
                && matches!(sound.id.as_str(), "battle-music" | "battle-door")
            {
                host.paused_except_loading()
            } else {
                host.paused()
            }
    }
    pub fn release(&mut self, stopped: &[String]) {
        let runtime = &mut self.0.ui.runtime;
        if runtime.device_audio {
            runtime
                .one_shots
                .retain(|sound| !stopped.contains(&sound.resource_id));
        }
    }
    pub fn observe<'a>(&mut self, sample: impl FnMut(&str) -> Option<PlaybackFeedback<'a>>) {
        observe(&mut self.0, sample);
    }
    pub fn at_end(&mut self, sound: &SceneSound) {
        let epoch = self.epoch();
        self.observe(|id| {
            (id == sound.id).then_some(PlaybackFeedback {
                resource: &sound.resource_id,
                serial: sound.restart_serial,
                epoch,
                position_ms: None,
                finished: true,
            })
        });
    }
}

fn observe<'a>(host: &mut GameHost, mut sample: impl FnMut(&str) -> Option<PlaybackFeedback<'a>>) {
    let epoch = host.audio_epoch;
    let runtime = &mut host.ui.runtime;
    if !runtime.device_audio {
        return;
    }
    let mut current = |id: &str, resource: &str, serial: u64| {
        sample(id).filter(|s| s.epoch == epoch && s.resource == resource && s.serial == serial)
    };
    runtime.one_shots.retain_mut(|sound| {
        let Some(s) = current(&sound.id, &sound.resource_id, sound.restart_serial) else {
            return true;
        };
        if let Some(position) = s.position_ms {
            sound.position_ms = Some(position);
        }
        !s.finished
    });
    let mut update =
        |(id, resource): (&str, &str), serial, position: &mut u64, finished: &mut bool| {
            if let Some(s) = current(id, resource, serial) {
                if let Some(value) = s.position_ms {
                    *position = value;
                }
                *finished |= s.finished;
            }
        };
    if let Some(cue) = runtime
        .sequence
        .as_mut()
        .and_then(|sequence| sequence.cues.front_mut())
        && let Some(identity) = presentation::native_cue_audio_identity(cue)
        && let Some(audio) = cue.audio.as_mut()
    {
        update(
            identity,
            cue.serial,
            &mut audio.position_ms,
            &mut audio.finished,
        );
    }
    if let Some(state) = runtime.spirit_audio.as_mut() {
        let identities = presentation::spirit_audio_identities(state);
        for (identity, audio) in identities
            .into_iter()
            .zip([Some(&mut state.appearance), state.description.as_mut()])
        {
            if let Some(audio) = audio {
                update(
                    identity,
                    state.serial,
                    &mut audio.position_ms,
                    &mut audio.finished,
                );
            }
        }
    }
    // A promotion can restart one buffer without replacing the payroll group.
    if let Some(state) = runtime.payroll_audio.as_mut() {
        for (identity, audio) in presentation::payroll_audio_identities().into_iter().zip([
            state.levelup.as_mut(),
            state.demotion.as_mut(),
            state.money.as_mut(),
        ]) {
            if let Some(audio) = audio {
                update(
                    identity,
                    audio.serial,
                    &mut audio.position_ms,
                    &mut audio.finished,
                );
            }
        }
    }
}

#[cfg(all(test, not(framework_regression)))]
mod tests {
    use super::*;
    #[test]
    fn device_feedback_respects_epoch_resource_serial_and_clock() {
        let mut host = GameHost::default();
        host.audio_epoch = 4;
        let good = PlaybackFeedback {
            resource: "sample",
            epoch: 4,
            serial: 2,
            position_ms: Some(123),
            finished: false,
        };
        host.ui.runtime.one_shots.push(SceneSound {
            id: "effect".into(),
            resource_id: "sample".into(),
            restart_serial: 2,
            paused: false,
            looped: false,
            preserve_cursor: false,
            position_ms: None,
        });
        observe(&mut host, |_| Some(good));
        assert_eq!(host.ui.runtime.one_shots[0].position_ms, None);
        host.ui.runtime.device_audio = true;
        for stale in [
            PlaybackFeedback { epoch: 3, ..good },
            PlaybackFeedback { serial: 3, ..good },
            PlaybackFeedback {
                resource: "other",
                ..good
            },
        ] {
            observe(&mut host, |_| {
                Some(PlaybackFeedback {
                    finished: true,
                    ..stale
                })
            });
            assert_eq!(host.ui.runtime.one_shots[0].position_ms, None);
        }
        observe(&mut host, |id| (id == "effect").then_some(good));
        assert_eq!(host.ui.runtime.one_shots[0].position_ms, Some(123));
        observe(&mut host, |_| {
            Some(PlaybackFeedback {
                position_ms: None,
                finished: true,
                ..good
            })
        });
        assert!(host.ui.runtime.one_shots.is_empty());
    }
}
