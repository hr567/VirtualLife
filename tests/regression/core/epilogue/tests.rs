use serde_json::Value;
use virtual_life_core::epilogue::*;
fn rules() -> EpilogueRules {
    let root: Value = serde_json::from_str(include_str!(
        "../../../../framework/data/catalog/rules.json"
    ))
    .unwrap();
    serde_json::from_value(root["epilogue"].clone()).unwrap()
}
#[test]
fn outro_boundaries_match_original_x86_with_real_victory_bytes() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../fixtures/original-epilogue-outros.json"
    ))
    .unwrap();
    let manifest: Value =
        serde_json::from_str(include_str!("../../../../framework/data/manifest.json")).unwrap();
    let rules = rules();
    assert_eq!(
        fixture["sourceSha256"],
        "e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0"
    );
    assert_eq!(fixture["entryPoint"], "0x00452260");
    assert_eq!(fixture["cases"].as_array().unwrap().len(), 2);
    for case in fixture["cases"].as_array().unwrap() {
        let victory = case["victory"].as_bool().unwrap();
        assert_eq!(case["victoryByte"], u64::from(victory));
        assert_eq!(case["nativePhase"], if victory { 3 } else { 2 });
        assert_eq!(
            case["openedClip"],
            if victory {
                "ProEpi\\aopen04.avi"
            } else {
                "ProEpi\\aopen03.avi"
            }
        );
        let source = case["sourceResource"].as_str().unwrap();
        let derived = case["derivedResource"].as_str().unwrap();
        assert_eq!(
            manifest["resources"][source]["sha256"],
            case["sourceClipSha256"]
        );
        assert_eq!(
            manifest["resources"][derived]["sha256"],
            case["derivedClipSha256"]
        );
        assert_eq!(manifest["resources"][derived]["derivedFrom"], source);
        let object = manifest["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|object| object["sha256"] == case["derivedClipSha256"])
            .unwrap();
        assert_eq!(object["media"]["durationMs"], case["durationMs"]);
        assert_eq!(object["media"]["frames"], case["decodedFrames"]);
        assert_eq!(object["media"]["frameRate"], case["frameRate"]);
        assert_eq!(object["media"]["decodedFramesVerified"], true);
        let duration = if victory {
            rules.outro_metadata.duration_ms
        } else {
            rules.loss_outro_metadata.duration_ms
        };
        assert_eq!(u64::from(duration), case["durationMs"].as_u64().unwrap());
        let mut game = EndingMovie::new(victory, &rules);
        // The generator enters phase 1 after its final subtitle, allowing the real
        // victory byte branch to choose the clip before the two boundary frames.
        game.subtitle_index = rules.subtitles[usize::from(victory)].len();
        game.tick(0, &rules);
        assert_eq!(game.phase, MoviePhase::Outro);
        assert_eq!(
            game.outgoing_video_time_ms,
            Some(rules.segments[game.segment].start_ms)
        );
        game = serde_json::from_value(serde_json::to_value(game).unwrap()).unwrap();
        assert!(game.outgoing_video_time_ms.is_some());
        assert_eq!(case["frames"].as_array().unwrap().len(), 2);
        for frame in case["frames"].as_array().unwrap() {
            game.tick(frame["elapsedMs"].as_u64().unwrap() as u32, &rules);
            let actual = serde_json::to_value(&game).unwrap();
            assert_eq!(
                game.phase != MoviePhase::Finished,
                frame["after"]["alive"].as_bool().unwrap(),
                "{case}"
            );
            assert_eq!(actual["phase"], frame["after"]["phase"]);
            assert_eq!(actual["videoTimeMs"], frame["after"]["videoTimeMs"]);
            assert_eq!(game.outgoing_video_time_ms, None);
            game = serde_json::from_value(actual).unwrap();
        }
    }
}
#[test]
fn victory_and_defeat_outros_end_at_their_own_original_frame_count() {
    let rules = rules();
    assert_eq!(rules.loss_outro_metadata.duration_ms, 11667);
    assert_eq!(rules.outro_metadata.duration_ms, 7792);
    for (victory, duration) in [(false, 11667), (true, 7792)] {
        let mut game = EndingMovie::new(victory, &rules);
        game.phase = MoviePhase::Outro;
        game.tick(duration - 1, &rules);
        assert_eq!(game.phase, MoviePhase::Outro);
        game.tick(1, &rules);
        assert_eq!(game.phase, MoviePhase::Finished);
    }
}
#[test]
fn caption_loop_keeps_last_drawn_video_at_stream_eof() {
    let rules = rules();
    for (victory, later_caption) in [(false, 5), (true, 6)] {
        let mut game = EndingMovie::new(victory, &rules);
        game.narration_started = true;
        game.tick(2_999, &rules);
        game.tick(1, &rules);
        assert_eq!(
            (game.displayed_video_time_ms, game.video_time_ms),
            (3_000, 0)
        );

        game.segment = 1;
        game.subtitle_index = later_caption;
        game.last_subtitle_ms = game.clock_ms;
        game.video_time_ms = 3_150;
        game.tick(1_800, &rules);
        assert_eq!(game.displayed_video_time_ms, 4_950);
        game.tick(50, &rules);
        assert_eq!(
            (game.displayed_video_time_ms, game.video_time_ms),
            (4_950, 3_150)
        );
        assert_eq!(game.displayed_subtitle, Some(later_caption));
        game.tick(1, &rules);
        assert_eq!(game.displayed_video_time_ms, 3_151);
    }
}
#[test]
fn credits_require_key_release_and_single_frame_scroll() {
    let rules = rules();
    let mut game = EndingCredits::new(&rules.credits);
    game.escape_released = true;
    game.tick(2500, &rules.credits);
    assert!(!game.fading_in);
    assert!(!game.fading_out);
    assert_eq!(game.offset, 359);
    game.s_pressed = true;
    game.tick(50, &rules.credits);
    assert_eq!(game.offset, 359);
    game.tick(1, &rules.credits);
    assert_eq!(game.offset, 319);
    game.input_s(false);
    game.tick(49, &rules.credits);
    game.input_escape();
    game.tick(1, &rules.credits);
    assert!(game.fading_out);
    assert_eq!(game.speed, -1);
    game.tick(2500, &rules.credits);
    assert!(!game.finished);
    assert_eq!(game.brightness, 0);
    game.tick(1, &rules.credits);
    assert!(game.finished);
}
#[test]
fn credits_replays_the_previous_picture_at_the_native_palette_boundary() {
    let rules = rules();
    let mut credits = EndingCredits::new(&rules.credits);
    for ms in [1999, 1, 1000, 1, 1999, 1] {
        credits.tick(ms, &rules.credits);
        assert!(credits.before_rotation.is_none());
    }
    credits = serde_json::from_value(serde_json::to_value(credits).unwrap()).unwrap();
    let expected = CreditsPicture {
        offset: credits.offset,
        brightness: credits.brightness,
    };
    credits.tick(1, &rules.credits);
    assert_eq!(credits.clock_ms, 5_002);
    assert_eq!(credits.before_rotation, Some(expected));
    credits.tick(0, &rules.credits);
    assert!(credits.before_rotation.is_none());

    let mut ending = EndingFlow::new(true, None, &rules);
    ending.phase = EndingPhase::Credits;
    ending.movie = None;
    ending.credits = Some(EndingCredits::new(&rules.credits));
    ending.tick(2500, &rules);
    ending.action("escape").unwrap();
    for ms in [1, 1000, 500, 1501] {
        ending.tick(ms, &rules);
    }
    assert_eq!(ending.phase, EndingPhase::EndImage);
    let retained = ending.credits.as_ref().unwrap().before_rotation.unwrap();
    assert_eq!(
        retained,
        CreditsPicture {
            offset: 357,
            brightness: 89
        }
    );
    ending.action("continue").unwrap();
    assert!(ending.credits.is_none());
}
#[test]
fn movie_keeps_caption_for_its_final_frame_and_waits_before_voice() {
    let rules = rules();
    let mut game = EndingMovie::new(true, &rules);
    game.tick(200, &rules);
    assert!(!game.narration_started);
    game.tick(1, &rules);
    assert!(game.narration_started);
    game.tick(500, &rules);
    assert_eq!(game.subtitle_index, 0);
    game.tick(1, &rules);
    assert_eq!(game.subtitle_index, 1);
    assert_eq!(game.displayed_subtitle, Some(0));
    game.tick(1, &rules);
    assert_eq!(game.displayed_subtitle, Some(1));
    game.escape_released = true;
    game.tick(1, &rules);
    assert_eq!(game.phase, MoviePhase::Finished);
}
#[test]
fn credits_rapid_s_edges_keep_only_the_final_event_and_expire_each_frame() {
    let rules = rules();
    let mut game = EndingCredits::new(&rules.credits);
    game.input_s(true);
    game.tick(51, &rules.credits);
    assert_eq!(game.speed, -40);
    game.input_s(false);
    game.input_s(true);
    game.input_s(false);
    let save = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&save).unwrap();
    for _ in 0..3 {
        game.tick(51, &rules.credits);
        assert_eq!(game.speed, -1);
        assert!(!game.s_pressed && !game.s_released);
    }
    game.input_s(true);
    game.tick(51, &rules.credits);
    game.input_s(true);
    game.tick(51, &rules.credits);
    assert!(!game.s_pressed);
    game.input_s(false);
    game.tick(51, &rules.credits);
    game.tick(51, &rules.credits);
    assert_eq!(game.speed, -1);
    game.input_s(false);
    game.tick(51, &rules.credits);
    game.input_s(true);
    game.tick(51, &rules.credits);
    game.tick(51, &rules.credits);
    assert_eq!(game.speed, -40);
    game.tick(2500, &rules.credits);
    game.input_escape();
    game.input_s(false);
    game.tick(1, &rules.credits);
    assert!(!game.fading_out);
    assert_eq!(game.speed, -1);
    game.input_s(true);
    game.input_escape();
    game.tick(1, &rules.credits);
    assert!(game.fading_out);
    assert_eq!(game.speed, -1);
}
#[test]
fn ending_frames_match_original_x86() {
    let mut rules = rules();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/original-epilogue.json")).unwrap();
    // The historical adapter reports a successful sample at any position in
    // the caption clip and uses AOPEN04's duration for both outros.
    rules.movie_metadata.duration_ms = u32::MAX;
    rules.loss_outro_metadata.duration_ms = rules.outro_metadata.duration_ms;
    for (sequence, row) in fixture["movies"].as_array().unwrap().iter().enumerate() {
        let mut game = EndingMovie::new(row["victory"].as_bool().unwrap(), &rules);
        for (frame, row) in row["frames"].as_array().unwrap().iter().enumerate() {
            game.escape_released = row["escape"].as_bool().unwrap();
            game.tick(row["elapsedMs"].as_u64().unwrap() as u32, &rules);
            let actual = serde_json::to_value(&game).unwrap();
            for (key, value) in row["after"].as_object().unwrap() {
                if game.phase == MoviePhase::Finished
                    && (key == "videoTimeMs" || key == "displayedVideoTimeMs")
                {
                    continue;
                }
                assert_eq!(&actual[key], value, "movie {sequence} frame {frame} {key}");
            }
        }
    }
    for (sequence, row) in fixture["credits"].as_array().unwrap().iter().enumerate() {
        let mut game = EndingCredits::new(&rules.credits);
        for (frame, row) in row["frames"].as_array().unwrap().iter().enumerate() {
            for action in row["actions"].as_array().unwrap() {
                match action.as_str().unwrap() {
                    "sDown" => game.input_s(true),
                    "sUp" => game.input_s(false),
                    "escape" => game.input_escape(),
                    _ => unreachable!(),
                }
            }
            game.tick(row["elapsedMs"].as_u64().unwrap() as u32, &rules.credits);
            let actual = serde_json::to_value(&game).unwrap();
            for (key, value) in row["after"].as_object().unwrap() {
                if value.is_null() {
                    continue;
                }
                assert_eq!(
                    &actual[key], value,
                    "credits {sequence} frame {frame} {key}"
                );
            }
        }
    }
}
