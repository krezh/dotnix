use super::*;
use crate::features::ai::state::{Credits, Freshness, Limit, Severity};

fn provider(source: Source, id: &str, used: f64) -> Provider {
    Provider {
        source,
        id: id.to_owned(),
        provider_id: "example".to_owned(),
        name: "Provider".to_owned(),
        account: format!("{id}@example.test"),
        plan: String::new(),
        limits: vec![Limit {
            id: "weekly".to_owned(),
            label: "Weekly".to_owned(),
            used,
            remaining: 100.0 - used,
            resets_at: None,
            duration_ms: None,
            severity: Severity::Ok,
            exhausts_at: None,
            expected: None,
            live_at: None,
        }],
        credits: None,
        fetched_at: 1000,
        freshness: Freshness::Fresh,
    }
}

fn state(providers: Vec<Provider>) -> State {
    State {
        providers: Arc::new(providers),
        ..State::default()
    }
}

fn order(view: &View, state: &State) -> Vec<(Source, String)> {
    view.ordered(state)
        .into_iter()
        .map(|provider| (provider.source, provider.id.clone()))
        .collect()
}

#[test]
fn picking_a_tab_slides_there_and_turns_back_from_where_it_is() {
    let mut view = View::default();
    view.pick_tab(Tab::Usage);
    assert_eq!(view.passing.from, None, "already there");

    view.pick_tab(Tab::Chat);
    assert_eq!(view.passing.from, Some(Tab::Usage));
    let now = Instant::now();
    for _ in 0..4 {
        view.passing.at.advance(1.0 / 60.0, now);
    }
    let came = view.passing.at.value();
    assert!(came > 0.0 && came < 1.0, "caught partway");

    view.pick_tab(Tab::Usage);
    assert_eq!(view.passing.from, Some(Tab::Chat));
    assert!(
        (view.passing.at.value() - (1.0 - came)).abs() < 0.001,
        "back from where it had got to"
    );

    for _ in 0..240 {
        Local::advance(&mut view, 1.0 / 60.0, now);
    }
    assert_eq!(view.passing.from, None, "done passing");
}

#[test]
fn refresh_changes_values_without_moving_open_tiles() {
    let initial = state(vec![
        provider(Source::Agy, "one", 20.0),
        provider(Source::Agy, "two", 10.0),
    ]);
    let mut view = View::default();
    view.sync(&initial, false);
    view.sync(&initial, true);

    let updated = state(vec![
        provider(Source::Agy, "two", 90.0),
        provider(Source::Agy, "one", 25.0),
    ]);
    view.sync(&updated, true);
    assert_eq!(
        order(&view, &updated),
        [
            (Source::Agy, "one".to_owned()),
            (Source::Agy, "two".to_owned())
        ]
    );
}

#[test]
fn removed_accounts_go_and_new_accounts_append() {
    let initial = state(vec![
        provider(Source::Agy, "one", 10.0),
        provider(Source::Agy, "two", 20.0),
    ]);
    let mut view = View::default();
    view.sync(&initial, true);

    let updated = state(vec![
        provider(Source::Agy, "new", 100.0),
        provider(Source::Agy, "two", 20.0),
    ]);
    view.sync(&updated, true);
    assert_eq!(
        order(&view, &updated),
        [
            (Source::Agy, "two".to_owned()),
            (Source::Agy, "new".to_owned())
        ]
    );
}

#[test]
fn matching_account_ids_from_different_clients_stay_apart() {
    let initial = state(vec![
        provider(Source::Agy, "same", 10.0),
        provider(Source::Claude, "same", 90.0),
    ]);
    assert_ne!(
        Account::of(&initial.providers[0]).element_id(),
        Account::of(&initial.providers[1]).element_id()
    );
}

#[test]
fn next_open_uses_current_urgency_order() {
    let initial = state(vec![
        provider(Source::Agy, "one", 90.0),
        provider(Source::Agy, "two", 10.0),
    ]);
    let mut view = View::default();
    view.sync(&initial, true);
    view.panel_closed();

    let updated = state(vec![
        provider(Source::Agy, "two", 100.0),
        provider(Source::Agy, "one", 0.0),
    ]);
    view.sync(&updated, false);
    view.sync(&updated, true);
    assert_eq!(
        order(&view, &updated),
        [
            (Source::Agy, "two".to_owned()),
            (Source::Agy, "one".to_owned())
        ]
    );
}

#[test]
fn empty_accounts_are_hidden_but_zero_usage_and_saved_credits_remain_visible() {
    let mut empty = provider(Source::Claude, "empty", 0.0);
    empty.limits.clear();
    let mut unused_credits = provider(Source::Agy, "unused-credits", 0.0);
    unused_credits.limits.clear();
    unused_credits.credits = Some(Credits {
        count: 0,
        expires_at: Some(5000),
        next: None,
    });
    let mut zero_usage = provider(Source::Agy, "zero", 0.0);
    zero_usage.freshness = Freshness::Stale;
    let mut credits = provider(Source::Agy, "credits", 0.0);
    credits.limits.clear();
    credits.credits = Some(Credits {
        count: 2,
        expires_at: None,
        next: None,
    });
    let report = state(vec![empty, unused_credits, zero_usage, credits]);
    let mut view = View::default();
    view.sync(&report, true);

    assert_eq!(
        order(&view, &report),
        [
            (Source::Agy, "zero".to_owned()),
            (Source::Agy, "credits".to_owned())
        ]
    );
}

#[test]
fn an_account_becoming_empty_returns_at_the_end_when_populated() {
    let initial = state(vec![
        provider(Source::Agy, "one", 30.0),
        provider(Source::Agy, "two", 10.0),
    ]);
    let mut view = View::default();
    view.sync(&initial, true);
    let mut empty = initial.providers[0].clone();
    empty.limits.clear();
    let updated = state(vec![empty, initial.providers[1].clone()]);
    view.sync(&updated, true);
    assert_eq!(order(&view, &updated), [(Source::Agy, "two".to_owned())]);

    let restored = state(vec![
        provider(Source::Agy, "one", 60.0),
        provider(Source::Agy, "two", 10.0),
    ]);
    view.sync(&restored, true);
    assert_eq!(
        order(&view, &restored),
        [
            (Source::Agy, "two".to_owned()),
            (Source::Agy, "one".to_owned())
        ]
    );
}

#[test]
fn unverified_badges_preserve_usage_instead_of_counting_down_to_reset() {
    use crate::features::ai::providers::usage::format;

    let mut account = provider(Source::Claude, "cached", 87.0);
    let limit = &mut account.limits[0];
    limit.resets_at = Some(120_000);
    limit.severity = Severity::Exhausted;
    for freshness in [Freshness::Cached, Freshness::Stale] {
        let before_reset = format::badge(limit, freshness, 60_000, true);
        let at_reset = format::badge(limit, freshness, 120_000, true);
        let after_reset = format::badge(limit, freshness, 180_000, true);
        assert_eq!(before_reset, at_reset);
        assert_eq!(at_reset, after_reset);
        assert!(after_reset.contains(&format::percent(87.0)));
        assert_ne!(
            before_reset,
            format::badge(limit, Freshness::Fresh, 60_000, true),
        );
    }
    assert_eq!(limit.used, 87.0);
}

#[test]
fn unverified_reset_changes_at_the_boundary_without_claiming_a_new_window() {
    use crate::features::ai::providers::usage::format;

    let at = Some(120_000);
    for freshness in [Freshness::Cached, Freshness::Stale] {
        let before = format::reset(at, freshness, 119_999);
        let passed = format::reset(at, freshness, 120_000);
        assert_ne!(before, passed);
        assert_eq!(passed, format::reset(at, freshness, 180_000));
        assert_ne!(passed, format::reset(at, Freshness::Fresh, 120_000));
    }
}

fn questions() -> Vec<Question> {
    ["Where?", "What?", "How often?"]
        .into_iter()
        .map(|text| Question {
            header: String::new(),
            text: text.to_owned(),
            multi: text == "What?",
            options: ["a", "b", "c"]
                .map(|label| (label.to_owned(), String::new()))
                .to_vec(),
        })
        .collect()
}

#[test]
fn questions_move_on_with_a_pick_or_skipped() {
    let asker = Asker::Session(7);
    let mut view = View::default();
    view.picks_mut(&asker).pick(0, 1, false);
    view.picks_mut(&asker).pick(0, 2, false);
    assert_eq!(view.picks(&asker).answers(&questions())[0], ["c"]);
    view.next_question(&asker);
    assert_eq!(view.picks(&asker).step, 1);

    view.next_question(&asker);
    assert_eq!(view.picks(&asker).step, 1, "a double click moves on once");
    view.moved = Instant::now().checked_sub(STEADY);
    view.next_question(&asker);
    assert_eq!(view.picks(&asker).step, 2);
}

#[test]
fn answers_come_as_listed_with_your_own_words_last() {
    let mut picks = Picks::default();
    assert!(!picks.answered());
    picks.pick(1, 2, true);
    picks.write(1, "mine".to_owned(), true);
    picks.pick(1, 0, true);
    assert_eq!(picks.count(1), 3);
    assert_eq!(
        picks.answers(&questions()),
        [
            vec![],
            vec!["a".to_owned(), "c".to_owned(), "mine".to_owned()],
            vec![]
        ]
    );
    picks.erase(1);
    picks.pick(1, 0, true);
    picks.pick(1, 2, true);
    assert!(!picks.answered());
}

#[test]
fn a_single_choice_takes_either_a_pick_or_your_own_words() {
    let mut picks = Picks::default();
    picks.pick(0, 1, false);
    picks.write(0, "mine".to_owned(), false);
    assert_eq!(picks.answers(&questions())[0], ["mine"]);
    picks.pick(0, 0, false);
    assert_eq!(picks.answers(&questions())[0], ["a"]);
}

#[test]
fn the_chats_picks_stay_apart_from_the_sessions_and_go_with_its_question() {
    let chat = Asker::Chat("one".to_owned());
    let mut view = View::default();
    view.picks_mut(&chat).pick(0, 1, false);
    view.picks_mut(&Asker::Session(7)).pick(0, 2, false);
    view.set_pending(Vec::new());
    assert_eq!(view.picks(&chat).count(0), 1);
    assert_eq!(view.picks(&Asker::Session(7)).count(0), 0);
    view.panel_closed();
    assert_eq!(
        view.picks(&chat).count(0),
        1,
        "kept while the panel is closed"
    );
    assert_eq!(view.picks(&Asker::Chat("two".to_owned())).count(0), 0);
    view.sync(&State::default(), false);
    assert_eq!(view.picks(&chat).count(0), 0, "nothing waits any more");
}

fn request(id: u64) -> Request {
    Request {
        id,
        session: "s".to_owned(),
        project: "p".to_owned(),
        ask: crate::features::ai::sessions::session::Ask::Permission {
            tool: "Bash".to_owned(),
            subject: Vec::new(),
            reason: String::new(),
            suggestion: None,
            input: serde_json::Value::Null,
        },
        received_at: 0,
        expires_at: 0,
        lifetime: 0,
    }
}

#[test]
fn an_answered_card_holds_presses_back() {
    let mut state = State {
        requests: Arc::new(vec![request(1), request(2)]),
        ..State::default()
    };
    let mut view = View::default();
    view.sync(&state, false);
    assert!(!view.steady(), "just appeared");
    view.moved = Instant::now().checked_sub(STEADY);
    assert!(view.steady());

    state.requests = Arc::new(vec![request(2)]);
    view.sync(&state, false);
    view.moved = Instant::now().checked_sub(STEADY);
    assert!(!view.steady(), "the first is still on its way out");
}

#[test]
fn agy_third_party_limits_stay_in_the_panel_only() {
    let mut agy = provider(Source::Agy, "agy", 10.0);
    agy.limits[0].id = "gemini-weekly".to_owned();
    for id in ["3p-5h", "3p-weekly"] {
        agy.limits.push(Limit {
            id: id.to_owned(),
            severity: Severity::Exhausted,
            used: 100.0,
            remaining: 0.0,
            ..agy.limits[0].clone()
        });
    }
    let full = state(vec![agy, provider(Source::Claude, "claude", 50.0)]);
    let mut view = View::default();
    view.sync(&full, true);
    let widget = View::widget_state(Some(&view), &full);
    assert!(widget.worst().is_none());
    assert_eq!(widget.providers[0].source, Source::Claude);
    assert_eq!(widget.providers[1].headline().unwrap().id, "gemini-weekly");
    assert_eq!(view.ordered(&full)[0].limits.len(), 3);
    assert_eq!(full.worst().unwrap().1.severity, Severity::Exhausted);
}
