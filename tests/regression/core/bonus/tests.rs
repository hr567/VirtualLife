use virtual_life_core::bonus::*;
use virtual_life_core::rng::ReplayRng;
#[test]
fn reward_animation_matches_1529_original_x86_frames_including_skip_rng() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-bonus.json")).unwrap();
    for case in vectors["cases"].as_array().unwrap() {
        let mut animation = BonusAnimation::new(
            case["before"].as_i64().unwrap() as i32,
            case["delta"].as_i64().unwrap() as i32,
        );
        let mut rng = ReplayRng::new(42);
        for frame in case["frames"].as_array().unwrap() {
            let now = frame["time"].as_u64().unwrap() as u32;
            let skip = case["skipAt"]
                .as_u64()
                .is_some_and(|time| u64::from(now) >= time);
            let active = animation.tick(now, &mut rng, skip);
            assert_eq!(active, frame["active"].as_bool().unwrap());
            let fields = [
                animation.value,
                animation.remaining_delta,
                animation.value_last_tick as i32,
                i32::from(animation.value_phase),
                animation.increment,
                animation.increment_last_tick as i32,
                i32::from(animation.increment_phase),
                animation.step_interval as i32,
                i32::from(animation.digit_count),
            ];
            assert_eq!(
                serde_json::to_value(fields).unwrap(),
                frame["fields"],
                "delta {} at {now}",
                case["delta"]
            );
            assert_eq!(u64::from(rng.state), frame["rngState"].as_u64().unwrap());
            assert_eq!(rng.draws, frame["rngDraws"].as_u64().unwrap());
            if active && animation.visible {
                let units: Vec<u8> = animation
                    .value_units
                    .into_iter()
                    .chain(animation.increment_units)
                    .collect();
                assert_eq!(serde_json::to_value(units).unwrap(), frame["units"]);
            }
        }
    }
}
