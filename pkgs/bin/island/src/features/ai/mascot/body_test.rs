use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Activity, Body, Feeling, Mood, Pose, Work, drawing};
use crate::{
    drawing::Shape,
    features::ai::{
        chat::conversation::{Chat, Line, Steps},
        mascot::jelly,
        sessions::session::{Activity as SessionActivity, Exchange, Session, Step, StepState},
        state::State,
    },
};

#[test]
fn each_feeling_is_found_by_its_name_and_looks_its_own() {
    for feeling in Feeling::ALL {
        assert_eq!(Feeling::named(feeling.name()), Some(feeling));
        assert_ne!(Pose::feeling(Some(feeling)), Pose::feeling(None));
    }
    assert_eq!(Feeling::named("unknown"), None);
}

fn mood(near: bool, loading: bool) -> Mood {
    Mood {
        activity: Activity::Rest,
        tired: 0.0,
        color: 0,
        cheer_color: 0,
        near,
        loading,
        warning: false,
    }
}

#[test]
fn it_breathes_evenly_however_long_it_has_run() {
    let start = Instant::now();
    let mut body = Body::new(true, mood(false, false), start, 1);
    let dt = 1.0 / 30.0;
    for frame in 0..36_000 {
        let before = body.breath_phase;
        body.step(dt, start + Duration::from_secs_f32(dt) * frame);
        let moved = (body.breath_phase - before).rem_euclid(super::BREATH_ROUND);
        assert!(moved < 0.1, "jumped {moved} at frame {frame}");
    }
}

fn settled_due(body: &mut Body, now: Instant) -> Option<Instant> {
    body.wake(now);
    body.due()
}

#[test]
fn nothing_stays_due_once_woken_while_the_pointer_is_near() {
    let start = Instant::now();
    let mut body = Body::new(true, mood(true, false), start, 1);
    let later = start + Duration::from_secs(60);
    assert!(settled_due(&mut body, later).is_some_and(|due| due > later));
}

#[test]
fn nothing_stays_due_once_woken_while_loading() {
    let start = Instant::now();
    let mut body = Body::new(true, mood(false, true), start, 1);
    let later = start + Duration::from_secs(60);
    assert!(settled_due(&mut body, later).is_some_and(|due| due > later));
}

#[test]
fn a_body_made_calm_turns_lively_when_told() {
    let mut body = Body::new(false, mood(false, false), Instant::now(), 1);
    assert!(body.is_settled());
    body.set_lively(true);
    assert!(!body.is_settled());
}

#[test]
fn nothing_due_is_left_behind_once_woken() {
    let start = Instant::now();
    for near in [false, true] {
        let mut body = Body::new(false, mood(near, false), start, 3);
        for step in 0..400 {
            let now = start + Duration::from_millis(step * 370);
            assert!(settled_due(&mut body, now).is_none_or(|due| due > now));
        }
    }
}

#[test]
fn four_quick_pokes_make_it_grumpy() {
    let start = Instant::now();
    let mut body = Body::new(false, mood(false, false), start, 1);
    for poke in 0..4 {
        body.poke(start + Duration::from_millis(poke * 200));
    }
    let now = start + Duration::from_millis(700);
    assert!(body.grumpy(now));
    assert!(!body.cheering(now));
    assert!(!body.grumpy(now + Duration::from_secs(3)));
}

#[test]
fn poking_while_asleep_pops_the_sleep_bubble_and_recovers() {
    let start = Instant::now();
    let asleep = Mood {
        activity: Activity::Asleep,
        ..mood(false, false)
    };
    let mut body = Body::new(false, asleep, start, 1);
    assert!(body.pose(start).bubble_pop.is_none());
    body.poke(start);
    assert!(
        body.pose(start + Duration::from_millis(100))
            .bubble_pop
            .is_some()
    );
    let later = start + Duration::from_secs(3);
    body.wake(later);
    assert!(body.pose(later).bubble_pop.is_none());
}

#[test]
fn it_dozes_off_after_a_long_rest_and_wakes_with_a_start() {
    let start = Instant::now();
    let mut body = Body::new(false, mood(false, false), start, 1);
    body.wake(start + Duration::from_secs(46));
    assert!(body.dozing);
    body.set(mood(true, false), start + Duration::from_secs(47));
    assert!(!body.dozing);
}

#[test]
fn several_finished_at_once_hop_again() {
    let start = Instant::now();
    let mut body = Body::new(false, mood(false, false), start, 1);
    body.cheer(start, 3);
    assert_eq!(body.encore, 2);
    let mut now = start;
    for _ in 0..240 {
        now += Duration::from_millis(16);
        body.step(0.016, now);
    }
    assert_eq!(body.encore, 0);
}

#[test]
fn its_eyes_follow_the_pointer_while_near() {
    let start = Instant::now();
    let mut body = Body::new(false, mood(true, false), start, 1);
    body.point(Some((3.0, 0.0)), start);
    assert!(body.look_x.target() > 0.5);
    body.point(Some((-3.0, 0.0)), start);
    assert!(body.look_x.target() < -0.5);
    body.point(None, start);
    assert_eq!(body.look_x.target(), 0.0);
}

#[test]
fn glances_stay_due_at_rest() {
    let start = Instant::now();
    let mut body = Body::new(true, mood(false, false), start, 1);
    let later = start + Duration::from_secs(60);
    let due = settled_due(&mut body, later).expect("a glance or blink is due");
    assert!(due > later);
    assert!(due < later + Duration::from_secs(10));
}

#[test]
fn writing_stays_grounded_without_bobbing() {
    let start = Instant::now();
    let writing = Mood {
        activity: Activity::Busy(Work::Writing),
        ..mood(false, false)
    };
    let mut body = Body::new(true, writing, start, 1);
    let mut now = start;
    for _ in 0..180 {
        now += Duration::from_millis(33);
        body.step(0.033, now);
        assert_eq!(body.lift, 0.0);
        assert!((body.squash.value() - 0.965).abs() < 0.06);
    }
}

#[test]
fn every_animated_scene_fits_inside_its_square_at_bar_and_panel_sizes() {
    let start = Instant::now();
    let scenarios = [
        mood(false, false),
        Mood {
            activity: Activity::Busy(Work::Writing),
            ..mood(false, false)
        },
        Mood {
            activity: Activity::Busy(Work::Reading),
            ..mood(false, false)
        },
        Mood {
            activity: Activity::Busy(Work::Running),
            ..mood(false, false)
        },
        Mood {
            activity: Activity::Busy(Work::Searching),
            ..mood(false, false)
        },
        Mood {
            activity: Activity::Busy(Work::Thinking),
            ..mood(false, false)
        },
        Mood {
            activity: Activity::Busy(Work::Delegating),
            ..mood(false, false)
        },
        Mood {
            activity: Activity::Asking,
            ..mood(false, false)
        },
        Mood {
            loading: true,
            ..mood(false, false)
        },
        Mood {
            warning: true,
            ..mood(false, false)
        },
        Mood {
            activity: Activity::Asleep,
            ..mood(false, false)
        },
    ];
    for scenario in scenarios {
        let mut body = Body::new(true, scenario, start, 2);
        if scenario.activity == Activity::Rest && !scenario.loading && !scenario.warning {
            body.cheer(start, 2);
        }
        let mut now = start;
        for step in 0..120 {
            now += Duration::from_millis(40);
            body.step(0.04, now);
            let pose = body.pose(now);
            for side in [22.0, 52.0] {
                let drawn = drawing(&pose, side);
                for shape in &drawn.shapes {
                    let points = match shape {
                        Shape::Fill { points, .. } | Shape::Stroke { points, .. } => {
                            points.as_slice()
                        }
                        Shape::Line { .. } => continue,
                    };
                    for &(x, y) in points {
                        assert!(
                            (-1.5..=side + 1.5).contains(&x) && (-1.5..=side + 1.5).contains(&y),
                            "clipped ({x:.2}, {y:.2}) outside {side}x{side} for {:?} at step {step}",
                            pose.scene
                        );
                    }
                }
            }
        }
    }
}

fn working_session(verb: &str, doing: &str) -> Session {
    let steps = if verb.is_empty() && doing == "Thinking" {
        Vec::new()
    } else {
        vec![Step {
            verb: verb.to_owned(),
            target: "target".to_owned(),
            state: StepState::Now,
            live: None,
            seq: 1,
        }]
    };
    Session {
        id: "s1".to_owned(),
        project: "dotnix".to_owned(),
        cwd: "/tmp/dotnix".to_owned(),
        model: String::new(),
        mode: String::new(),
        activity: SessionActivity::Working,
        doing: doing.to_owned(),
        history: vec![Exchange {
            prompt: "hi".to_owned(),
            steps,
            reply: String::new(),
            seq: 1,
            reply_seq: 0,
        }],
        seq: 1,
        started_at: 0,
        active_at: 0,
    }
}

#[test]
fn jelly_maps_session_steps_and_chat_states_to_acted_out_work() {
    for (verb, doing, expected) in [
        ("Read", "Reading body.rs", Work::Reading),
        ("Fetch", "Fetching docs", Work::Reading),
        ("Write", "Writing props.rs", Work::Writing),
        ("Edit", "Editing body.rs", Work::Writing),
        ("Run", "Running cargo test", Work::Running),
        ("", "Run unit tests", Work::Running),
        ("Search", "Searching \"mascot\"", Work::Searching),
        ("Find", "Finding *.rs", Work::Searching),
        ("Search the web", "Searching the web", Work::Searching),
        ("Agent", "Running an agent: research", Work::Delegating),
        ("", "Thinking", Work::Thinking),
    ] {
        let state = State {
            sessions: Arc::new(vec![working_session(verb, doing)]),
            ..State::default()
        };
        assert_eq!(
            jelly::activity(&state),
            Activity::Busy(expected),
            "verb={verb:?} doing={doing:?}"
        );
    }

    let thinking_chat = State {
        chat: Arc::new(Chat {
            busy: true,
            ..Chat::default()
        }),
        ..State::default()
    };
    assert_eq!(
        jelly::activity(&thinking_chat),
        Activity::Busy(Work::Thinking)
    );

    let writing_chat = State {
        chat: Arc::new(Chat {
            busy: true,
            lines: vec![Arc::new(Line {
                steps: Steps::default(),
                mine: false,
                text: "Hello".to_owned(),
                model: 0,
                effort: 0,
                at: 0,
                took_ms: None,
                stopped: false,
                asked: Vec::new(),
                waited_ms: 0,
            })],
            ..Chat::default()
        }),
        ..State::default()
    };
    assert_eq!(
        jelly::activity(&writing_chat),
        Activity::Busy(Work::Writing)
    );

    let searching_chat = State {
        chat: Arc::new(Chat {
            busy: true,
            activity: Some("searching the web".into()),
            ..Chat::default()
        }),
        ..State::default()
    };
    assert_eq!(
        jelly::activity(&searching_chat),
        Activity::Busy(Work::Searching)
    );

    let reading_chat = State {
        chat: Arc::new(Chat {
            busy: true,
            activity: Some("reading a page".into()),
            ..Chat::default()
        }),
        ..State::default()
    };
    assert_eq!(
        jelly::activity(&reading_chat),
        Activity::Busy(Work::Reading)
    );
}
