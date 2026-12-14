use std::time::Duration;

use super::Drift;

#[test]
fn it_goes_on_as_smoothly_after_weeks() {
    let late = Duration::from_secs(40 * 24 * 3600);
    let frame = Duration::from_millis(16);
    let [first, second] = [late, late + frame].map(|at| Drift::at(at, 1.0).uniform());
    for (before, after) in first.into_iter().zip(second) {
        let step = (after - before).abs();
        assert!(step < 0.02 || step > 6.2, "{step}");
    }
    assert_ne!(first, second);
}
