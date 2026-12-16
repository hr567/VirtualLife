//! The Bevy window, input and audio lifecycle for the browser client.
use crate::{
    audio::synchronization::{PlaybackState, WaveCache, out_of_sync},
    pixels::*,
    runtime::*,
    scene::*,
};
use bevy::{
    audio::{PlaybackSettings, Volume},
    prelude::*,
    window::WindowResolution,
};
use std::{collections::HashMap, time::Duration};

struct AudioTrack {
    entity: Entity,
    resource: String,
    serial: u64,
    epoch: u64,
    origin: Duration,
    duration: Duration,
    applied: Option<PlaybackState>,
    wanted: bool,
}
#[derive(Resource, Default)]
struct PlayingAudio(HashMap<String, AudioTrack>);
#[derive(Resource, Default)]
struct AudioWaves(WaveCache<Handle<AudioSource>>);

pub fn configure(app: &mut App) {
    let plugins = DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "虚拟人生".into(),
            canvas: Some("#game-canvas".into()),
            resolution: WindowResolution::new(640, 480),
            fit_canvas_to_parent: true,
            prevent_default_event_handling: false,
            ..default()
        }),
        ..default()
    });
    app.add_plugins(plugins);
    app.add_plugins(crate::input::InputPlugin)
        .init_resource::<PlayingAudio>()
        .init_resource::<AudioWaves>()
        .add_systems(Update, receive_audio_feedback.before(receive_platform))
        .add_systems(
            Update,
            bind_audio_clock.after(apply_actions).before(advance_game),
        )
        // Bevy attaches sinks via deferred PostUpdate commands. Finish that
        // queue before retiring a player (e.g. when skipping the opening).
        // New players are still picked up on the following frame.
        .add_systems(Last, synchronize_audio);
    #[cfg(feature = "test-api")]
    app.add_systems(Last, inspect_audio.after(synchronize_audio));
}

fn bind_audio_clock(mut host: ResMut<GameHost>) {
    host.ui.runtime.device_audio = !host.test_clock && host.audio_device_available != Some(false);
    host.ui.runtime.audio_disabled = !host.test_clock && host.audio_device_available == Some(false);
}

/// Consume the previous device state before this update can request another
/// Play, rewind, or full restore. Feedback cannot create or revive a cue.
fn receive_audio_feedback(
    mut host: ResMut<GameHost>,
    playing: Res<PlayingAudio>,
    sinks: Query<&AudioSink>,
) {
    host.ui.runtime.device_audio = !host.test_clock && host.audio_device_available != Some(false);
    host.ui.runtime.audio_disabled = !host.test_clock && host.audio_device_available == Some(false);
    if !host.ui.runtime.device_audio {
        return;
    }
    let epoch = host.audio_epoch;
    host.ui.runtime.one_shots.retain_mut(|sound| {
        let Some(track) = playing.0.get(&sound.id).filter(|track| {
            track.epoch == epoch
                && track.resource == sound.resource_id
                && track.serial == sound.restart_serial
        }) else {
            return true;
        };
        let Ok(sink) = sinks.get(track.entity) else {
            return true;
        };
        if sink.empty() {
            return false;
        }
        sound.position_ms = Some(
            track
                .origin
                .saturating_add(sink.position())
                .min(track.duration)
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
        );
        true
    });
    if let Some(cue) = host
        .ui
        .runtime
        .sequence
        .as_mut()
        .and_then(|sequence| sequence.cues.front_mut())
    {
        if let Some((id, resource)) = crate::presentation::native_cue_audio_identity(cue) {
            if let Some(track) = playing.0.get(id).filter(|track| {
                track.epoch == epoch && track.resource == resource && track.serial == cue.serial
            }) {
                if let (Some(audio), Ok(sink)) = (cue.audio.as_mut(), sinks.get(track.entity)) {
                    audio.position_ms = track
                        .origin
                        .saturating_add(sink.position())
                        .min(track.duration)
                        .as_millis()
                        .min(u128::from(u64::MAX)) as u64;
                    audio.finished |= sink.empty();
                }
            }
        }
    }
    if let Some(state) = host.ui.runtime.spirit_audio.as_mut() {
        let identities = crate::presentation::spirit_audio_identities(state);
        let serial = state.serial;
        for ((id, resource), audio) in identities
            .into_iter()
            .zip([Some(&mut state.appearance), state.description.as_mut()])
        {
            let Some(audio) = audio else {
                continue;
            };
            let Some(track) = playing.0.get(id).filter(|track| {
                track.epoch == epoch && track.resource == resource && track.serial == serial
            }) else {
                continue;
            };
            let Ok(sink) = sinks.get(track.entity) else {
                continue;
            };
            audio.position_ms = track
                .origin
                .saturating_add(sink.position())
                .min(track.duration)
                .as_millis()
                .min(u128::from(u64::MAX)) as u64;
            audio.finished |= sink.empty();
        }
    }
    if let Some(state) = host.ui.runtime.payroll_audio.as_mut() {
        // One payday owns three buffers; an explicit mastery Play can replace
        // only the levelup playback episode while retaining the same group.
        for ((id, resource), audio) in crate::presentation::payroll_audio_identities()
            .into_iter()
            .zip([
                state.levelup.as_mut(),
                state.demotion.as_mut(),
                state.money.as_mut(),
            ])
        {
            let Some(audio) = audio else {
                continue;
            };
            let Some(track) = playing.0.get(id).filter(|track| {
                track.epoch == epoch && track.resource == resource && track.serial == audio.serial
            }) else {
                continue;
            };
            let Ok(sink) = sinks.get(track.entity) else {
                continue;
            };
            audio.position_ms = track
                .origin
                .saturating_add(sink.position())
                .min(track.duration)
                .as_millis()
                .min(u128::from(u64::MAX)) as u64;
            audio.finished |= sink.empty();
        }
    }
}

fn synchronize_audio(
    mut commands: Commands,
    mut host: ResMut<GameHost>,
    scene: Res<CurrentScene>,
    bank: Res<ImageBank>,
    mut sources: ResMut<Assets<AudioSource>>,
    mut playing: ResMut<PlayingAudio>,
    mut waves: ResMut<AudioWaves>,
    mut sinks: Query<(&mut PlaybackSettings, Option<&mut AudioSink>)>,
    #[cfg(feature = "test-api")] mut audio_observations: ResMut<TestAudioState>,
) {
    // These are scene-level buffer releases (native Play/Stop instead sets
    // SceneSound.paused). Drop queued sources too, including pending players,
    // so clearing a temporary stop marker cannot recreate a released buffer.
    if host.ui.runtime.device_audio {
        host.ui
            .runtime
            .one_shots
            .retain(|sound| !scene.0.stopped_sounds.contains(&sound.resource_id));
    }
    // Mark and retain in linear time without allocating a wanted map, ended
    // vector or cloned IDs each frame. Last occurrence still wins for an ID.
    for track in playing.0.values_mut() {
        track.wanted = false;
    }
    for sound in &scene.0.sounds {
        if let Some(track) = playing.0.get_mut(&sound.id) {
            track.wanted = host.audio_epoch == track.epoch
                && sound.resource_id == track.resource
                && sound.restart_serial == track.serial;
        }
    }
    playing.0.retain(|_id, track| {
        let keep = track.wanted && !scene.0.stopped_sounds.contains(&track.resource);
        if !keep {
            #[cfg(feature = "test-api")]
            {
                let reason = if scene.0.stopped_sounds.contains(&track.resource) {
                    "resource-stopped"
                } else if scene.0.sounds.iter().any(|sound| sound.id == *_id) {
                    "replaced"
                } else {
                    "scene-removed"
                };
                let sink = sinks.get(track.entity).ok().and_then(|(_, sink)| sink);
                record_audio_stop(
                    &mut audio_observations,
                    _id,
                    track,
                    sink,
                    reason,
                    host.ui.time_ms,
                );
            }
            commands.entity(track.entity).despawn();
        }
        keep
    });
    waves.0.retain(|id| {
        scene.0.sounds.iter().any(|sound| sound.resource_id == id)
            && !scene.0.stopped_sounds.iter().any(|stopped| stopped == id)
    });
    let volume = Volume::Linear(host.ui.volume as f32 / 100.0);
    let game_paused = host.paused();
    let ui_paused = host.hidden
        || host.loading
        || host.error.is_some()
        || host.ui.screen == Screen::Exited
        || host.test_clock && host.frame_ms == 0;
    for sound in &scene.0.sounds {
        let keep_battle_audio_playing = host.loading
            && !host.test_clock
            && matches!(sound.id.as_str(), "battle-music" | "battle-door")
            && playing
                .0
                .get(&sound.id)
                .is_some_and(|track| track.applied.is_some_and(|state| !state.paused));
        let paused = sound.paused
            || if sound.id.starts_with("ui-") || sound.id == "map-music" {
                ui_paused
            } else if keep_battle_audio_playing {
                host.paused_except_loading()
            } else {
                game_paused
            };
        if scene.0.stopped_sounds.contains(&sound.resource_id) {
            continue;
        }
        let Some(wave) = waves.0.resolve(&sound.resource_id, bank.revision, || {
            bank.bytes(&sound.resource_id)
        }) else {
            continue;
        };
        let mut restart = false;
        if let Some(track) = playing.0.get_mut(&sound.id) {
            if let Ok((mut settings, sink)) = sinks.get_mut(track.entity) {
                let state = PlaybackState {
                    volume: host.ui.volume,
                    paused,
                };
                if let Some(mut sink) = sink {
                    // The sink is inserted asynchronously by Bevy. Always apply
                    // its first state, then touch Rodio only when controls change.
                    let changes = state.changes_from(track.applied);
                    if changes.volume.is_some() {
                        sink.set_volume(volume);
                    }
                    if let Some(paused) = changes.paused {
                        if paused { sink.pause() } else { sink.play() }
                    }
                    track.applied = Some(state);
                    if !sound.preserve_cursor && !paused && sound.position_ms.is_some() {
                        let expected = wave
                            .info
                            .position(sound.position_ms.unwrap_or(0), sound.looped);
                        restart = expected.is_none()
                            || out_of_sync(
                                track.origin,
                                sink.position(),
                                track.duration,
                                expected,
                                sound.looped,
                            );
                    }
                } else {
                    // PlaybackSettings controls queued sources, not an already
                    // playing sink. Do not lose changes while a device unlocks.
                    if settings.volume.to_linear() != volume.to_linear() {
                        settings.volume = volume;
                    }
                    if settings.paused != paused {
                        settings.paused = paused;
                    }
                }
            }
        }
        if restart {
            if let Some(track) = playing.0.remove(&sound.id) {
                #[cfg(feature = "test-api")]
                {
                    let sink = sinks.get(track.entity).ok().and_then(|(_, sink)| sink);
                    record_audio_stop(
                        &mut audio_observations,
                        &sound.id,
                        &track,
                        sink,
                        "resynchronized",
                        host.ui.time_ms,
                    );
                }
                commands.entity(track.entity).despawn();
            }
        }
        if !playing.0.contains_key(&sound.id) {
            let Some(origin) = wave
                .info
                .position(sound.position_ms.unwrap_or(0), sound.looped)
            else {
                // A restored cursor can already be at the end while the old
                // device had not yet reported empty. No new PCM can be queued
                // here; pending asset/sink creation above remains unaffected.
                if host.ui.runtime.device_audio {
                    host.ui.runtime.one_shots.retain(|queued| {
                        queued.id != sound.id
                            || queued.resource_id != sound.resource_id
                            || queued.restart_serial != sound.restart_serial
                    });
                    if let Some(cue) = host
                        .ui
                        .runtime
                        .sequence
                        .as_mut()
                        .and_then(|sequence| sequence.cues.front_mut())
                    {
                        if cue.serial == sound.restart_serial
                            && crate::presentation::native_cue_audio_identity(cue)
                                == Some((sound.id.as_str(), sound.resource_id.as_str()))
                        {
                            if let Some(audio) = cue.audio.as_mut() {
                                audio.finished = true;
                            }
                        }
                    }
                    if let Some(state) = host
                        .ui
                        .runtime
                        .spirit_audio
                        .as_mut()
                        .filter(|state| state.serial == sound.restart_serial)
                    {
                        let identities = crate::presentation::spirit_audio_identities(state);
                        for ((id, resource), audio) in identities
                            .into_iter()
                            .zip([Some(&mut state.appearance), state.description.as_mut()])
                        {
                            if id == sound.id && resource == sound.resource_id {
                                if let Some(audio) = audio {
                                    audio.finished = true;
                                }
                            }
                        }
                    }
                    if let Some(state) = host.ui.runtime.payroll_audio.as_mut() {
                        for ((id, resource), audio) in
                            crate::presentation::payroll_audio_identities()
                                .into_iter()
                                .zip([
                                    state.levelup.as_mut(),
                                    state.demotion.as_mut(),
                                    state.money.as_mut(),
                                ])
                        {
                            let Some(audio) = audio else {
                                continue;
                            };
                            if audio.serial == sound.restart_serial
                                && id == sound.id
                                && resource == sound.resource_id
                            {
                                audio.finished = true;
                            }
                        }
                    }
                }
                continue;
            };
            let handle = if origin.is_zero() {
                // Repeated UI cues can share the immutable, unpositioned asset.
                // Each player still owns its independent decoder/sink and tail.
                wave.source
                    .get_or_insert_with(|| {
                        sources.add(AudioSource {
                            bytes: wave.bytes.clone(),
                        })
                    })
                    .clone()
            } else {
                let bytes = crate::audio::positioned_wave(
                    wave.bytes.clone(),
                    wave.info,
                    origin,
                    sound.looped,
                );
                sources.add(AudioSource { bytes })
            };
            let settings = PlaybackSettings {
                mode: if sound.looped {
                    bevy::audio::PlaybackMode::Loop
                } else {
                    bevy::audio::PlaybackMode::Once
                },
                volume,
                paused,
                ..default()
            };
            let entity = commands.spawn((AudioPlayer::new(handle), settings)).id();
            playing.0.insert(
                sound.id.clone(),
                AudioTrack {
                    entity,
                    resource: sound.resource_id.clone(),
                    serial: sound.restart_serial,
                    epoch: host.audio_epoch,
                    origin,
                    duration: wave.duration,
                    applied: None,
                    wanted: true,
                },
            );
        }
    }
}

/// Capture the sink at the removal site, before deferred despawn can erase it.
/// Polling sees only earlier snapshots and can miss a complete tail.
#[cfg(feature = "test-api")]
fn record_audio_stop(
    observed: &mut TestAudioState,
    id: &str,
    track: &AudioTrack,
    sink: Option<&AudioSink>,
    reason: &str,
    app_time_ms: u64,
) {
    if observed.stops.len() == 128 {
        observed.stops.remove(0);
    }
    observed.stops.push(serde_json::json!({
        "id":id,"entity":format!("{:?}",track.entity),"resource":track.resource,
        "serial":track.serial,"originMs":track.origin.as_millis() as u64,
        "durationMs":track.duration.as_millis() as u64,"reason":reason,"appTimeMs":app_time_ms,
        "paused":sink.map(|sink| sink.is_paused()),"empty":sink.map(|sink| sink.empty()),
        "positionMs":sink.map(|sink| sink.position().as_millis() as u64),
    }));
}

/// Observe actual Bevy players and sinks; the test build cannot mutate them.
#[cfg(feature = "test-api")]
fn inspect_audio(
    playing: Res<PlayingAudio>,
    scene: Res<CurrentScene>,
    sinks: Query<(&PlaybackSettings, Option<&AudioSink>)>,
    mut observed: ResMut<TestAudioState>,
) {
    let mut tracks = playing
        .0
        .iter()
        .map(|(id, track)| {
            let sink = sinks.get(track.entity).ok().and_then(|(_, sink)| sink);
            let sound = scene.0.sounds.iter().rev().find(|sound| sound.id == *id);
            serde_json::json!({
                "id":id,"entity":format!("{:?}",track.entity),"resource":track.resource,
                "serial":track.serial,"originMs":track.origin.as_millis() as u64,
                "paused":sink.map(|sink| sink.is_paused()),
                "positionMs":sink.map(|sink| sink.position().as_millis() as u64),
                "durationMs":track.duration.as_millis() as u64,
                "expectedPositionMs":sound.and_then(|sound| sound.position_ms),
                "preserveCursor":sound.map(|sound| sound.preserve_cursor),
            })
        })
        .collect::<Vec<_>>();
    tracks.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    observed.tracks = serde_json::Value::Array(tracks);
}
