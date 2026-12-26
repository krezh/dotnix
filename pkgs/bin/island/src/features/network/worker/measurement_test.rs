use super::{SLOTS, push};

#[test]
fn a_history_keeps_only_as_many_samples_as_a_chart_shows() {
    let mut history = Vec::new();
    for value in 0..(SLOTS + 5) {
        push(&mut history, value as f32);
    }
    assert_eq!(history.len(), SLOTS);
    assert_eq!(history[0], 5.0);
}
