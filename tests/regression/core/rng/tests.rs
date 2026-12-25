use virtual_life_core::rng::*;
#[test]
fn save_restores_the_next_draw() {
    let mut first = ReplayRng::new(1999);
    first.next_rand();
    let mut restored: ReplayRng =
        serde_json::from_str(&serde_json::to_string(&first).unwrap()).unwrap();
    for _ in 0..100 {
        assert_eq!(first.next_rand(), restored.next_rand());
    }
}
#[test]
fn original_msvc_sequence_and_equal_endpoint_behavior() {
    let mut rng = ReplayRng::new(1);
    assert_eq!(rng.inclusive(3, 3).unwrap(), 3);
    assert_eq!(rng.draws, 0);
    assert_eq!(
        (0..5).map(|_| rng.next_rand()).collect::<Vec<_>>(),
        [41, 18467, 6334, 26500, 19169]
    );
}
#[test]
fn matches_original_x86_execution_vectors() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/original-core.json")).unwrap();
    for case in vectors["random"].as_array().unwrap() {
        let mut rng = ReplayRng::new(case["seed"].as_u64().unwrap());
        for expected in case["values"].as_array().unwrap() {
            assert_eq!(u64::from(rng.next_rand()), expected.as_u64().unwrap());
        }
        assert_eq!(u64::from(rng.state), case["finalState"].as_u64().unwrap());
    }
}
