use std::cmp::Ordering;

use super::{format, tooltip::window};
use crate::features::ai::{
    Ai,
    state::{Credits, Grant, Limit, Provider, Severity, Source, State},
    view::{Account, View},
};
use crate::{
    components::{
        badge::Mark,
        card,
        ledger::{Bar, Columns, Entry, Folded, Ledger},
        timeline::{Pin, Side, Span, Timeline},
    },
    features::PanelCx,
    panel::{Block, Change, PromptView, SharedString, Text, Tone},
    theme::{GREEN, MAUVE, OVERLAY1, OVERLAY2, RED, SUBTEXT1, TEXT, YELLOW},
    tooltip::{Row, Tooltip},
    units::{capitalise, plural, truncate},
};
use chrono::{Local, TimeZone, Timelike};
use std::path::Path;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const WEEK_MS: i64 = 7 * DAY_MS;
const SOON_MS: i64 = 6 * 60 * 60 * 1000;
const SHORT_MS: i64 = 5 * 60 * 60 * 1000;
const MAX_SWIMLANES: usize = 2;
const SPAN_GAP: f32 = 0.025;
const PIN_CLUSTER_GAP: f32 = 0.22;

pub(in crate::features::ai) struct Seen<'a> {
    pub(in crate::features::ai) provider: &'a Provider,
    pub(in crate::features::ai) sources: Vec<Source>,
}

pub(in crate::features::ai) struct FleetCounts {
    pub(in crate::features::ai) total: usize,
    pub(in crate::features::ai) ready: usize,
    pub(in crate::features::ai) with_limits: usize,
    pub(in crate::features::ai) ready_with_limits: usize,
    pub(in crate::features::ai) hot: usize,
}

fn same_account(one: &Provider, other: &Provider) -> bool {
    if one.account.is_empty() || other.account.is_empty() {
        return one.id == other.id;
    }
    one.provider_id == other.provider_id && one.account == other.account
}

fn fresher(one: &Provider, other: &Provider) -> bool {
    (one.freshness.is_fresh(), one.fetched_at) > (other.freshness.is_fresh(), other.fetched_at)
}

pub(in crate::features::ai) fn accounts<'a>(providers: &[&'a Provider]) -> Vec<Seen<'a>> {
    let mut seen: Vec<Seen<'a>> = Vec::new();
    for &provider in providers {
        match seen
            .iter_mut()
            .find(|known| same_account(known.provider, provider))
        {
            Some(known) => {
                if fresher(provider, known.provider) {
                    known.provider = provider;
                }
                if !known.sources.contains(&provider.source) {
                    known.sources.push(provider.source);
                }
            }
            None => seen.push(Seen {
                provider,
                sources: vec![provider.source],
            }),
        }
    }
    seen
}

fn summarize_fleet(seen: &[Seen<'_>]) -> FleetCounts {
    let mut counts = FleetCounts {
        total: seen.len(),
        ready: 0,
        with_limits: 0,
        ready_with_limits: 0,
        hot: 0,
    };
    for item in seen {
        let provider = item.provider;
        let has_limits = !provider.limits.is_empty();
        if has_limits {
            counts.with_limits += 1;
        }
        let exhausted = provider
            .limits
            .iter()
            .any(|limit| limit.severity == Severity::Exhausted);
        if !exhausted {
            counts.ready += 1;
            if has_limits {
                counts.ready_with_limits += 1;
            }
            if provider
                .limits
                .iter()
                .any(|limit| provider.freshness_of(limit).is_fresh() && limit.exhausts_at.is_some())
            {
                counts.hot += 1;
            }
        }
    }
    counts
}

fn counts_of(state: &State, keep: impl Fn(&Provider) -> bool) -> FleetCounts {
    let providers: Vec<&Provider> = state
        .providers
        .iter()
        .filter(|provider| !provider.is_empty() && keep(provider))
        .collect();
    summarize_fleet(&accounts(&providers))
}

pub(in crate::features::ai) fn fleet_counts(sources: &[Source], state: &State) -> FleetCounts {
    counts_of(state, |provider| sources.contains(&provider.source))
}

pub(in crate::features::ai) fn all_fleet_counts(state: &State) -> FleetCounts {
    counts_of(state, |_| true)
}

fn unwrap_leading_parens(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(after_open) = trimmed.strip_prefix('(')
        && let Some(close) = after_open.find(')')
    {
        let inner = after_open[..close].trim();
        let rest = after_open[close + 1..].trim_start();
        if !inner.is_empty() {
            return if rest.is_empty() {
                inner.to_owned()
            } else {
                format!("{inner} {rest}")
            };
        }
    }
    trimmed.to_owned()
}

fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or_default()
}

/// Strips a word every limit of the account starts with, then unwraps an orphaned leading `(…)`
/// qualifier such as `"(Argon) · Weekly"` into `"Argon · Weekly"`.
pub(super) fn short_label(label: &str, limits: &[Limit]) -> String {
    let shared = first_word(label);
    let all_share = limits.len() > 1
        && !shared.is_empty()
        && limits
            .iter()
            .all(|limit| first_word(&limit.label) == shared);
    let stripped = if all_share {
        let rest = label[shared.len()..]
            .trim_start_matches(|c: char| c.is_whitespace() || c == '•' || c == '·');
        if rest.is_empty() { label } else { rest }
    } else {
        label
    };
    unwrap_leading_parens(stripped)
}

fn resets(credits: &Credits, now: i64) -> Option<String> {
    if credits.count == 0 {
        return None;
    }
    let count = plural(credits.count, "reset", "resets");
    Some(match credits.expires_at {
        Some(at) if at <= now => format!("{count} expired"),
        Some(at) => format!("{count} · {} left", format::countdown(at, now)),
        None => count,
    })
}

fn credit_chip(credits: &Credits, now: i64) -> Option<(SharedString, u32)> {
    if credits.count == 0 {
        return None;
    }
    let count = plural(credits.count, "reset", "resets");
    Some(match credits.expires_at {
        Some(at) if at <= now => (format!("{count} exp").into(), YELLOW),
        _ => (count.into(), GREEN),
    })
}

fn pool_order(one: &Limit, other: &Limit) -> Ordering {
    let spent = |limit: &Limit| limit.severity == Severity::Exhausted;
    spent(other)
        .cmp(&spent(one))
        .then_with(|| match (one.exhausts_at, other.exhausts_at) {
            (Some(a), Some(b)) => a.cmp(&b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        })
        .then_with(|| other.used.total_cmp(&one.used))
        .then_with(|| {
            other
                .duration_ms
                .unwrap_or(0)
                .cmp(&one.duration_ms.unwrap_or(0))
        })
}

pub(super) fn bar_color(limit: &Limit, fresh: bool) -> u32 {
    if !fresh {
        OVERLAY2
    } else if limit.exhausts_at.is_some() && limit.severity != Severity::Exhausted {
        YELLOW
    } else {
        format::quota_color(limit)
    }
}

fn brand_color(provider: &Provider) -> u32 {
    provider.brand().color
}

fn short_provider(name: &str) -> &str {
    name.strip_prefix("Google ")
        .or_else(|| name.strip_prefix("OpenAI "))
        .or_else(|| name.strip_prefix("GitHub "))
        .unwrap_or(name)
}

fn weekday_short(at: i64, now: i64) -> String {
    let local = |ms: i64| Local.timestamp_millis_opt(ms).single();
    match (local(at), local(now)) {
        (Some(due), Some(today)) if due.date_naive() == today.date_naive() => "today".to_owned(),
        (Some(due), _) => due.format("%a").to_string(),
        (None, _) => format::countdown(at, now),
    }
}

fn weekday_time(at: i64, now: i64) -> String {
    if at - now < SOON_MS {
        return format!("in {}", format::countdown(at, now));
    }
    day_time(at, now)
}

/// `Mon 09:00`, or `today 09:00`.
fn day_time(at: i64, now: i64) -> String {
    let local = |ms: i64| Local.timestamp_millis_opt(ms).single();
    let Some(due) = local(at) else {
        return format!("in {}", format::countdown(at, now));
    };
    let day = match local(now) {
        Some(today) if due.date_naive() == today.date_naive() => "today".to_owned(),
        _ => due.format("%a").to_string(),
    };
    format!("{day} {:02}:{:02}", due.hour(), due.minute())
}

fn weekday_axis(now: i64) -> Vec<SharedString> {
    (0..=7)
        .map(|day| {
            if day == 0 {
                return SharedString::from("Now");
            }
            Local
                .timestamp_millis_opt(now + day * DAY_MS)
                .single()
                .map_or_else(
                    || SharedString::from(format!("{day}d")),
                    |dt| SharedString::from(dt.format("%a").to_string()),
                )
        })
        .collect()
}

fn scope(limit: &Limit) -> Option<&str> {
    let (first, second) = limit.label.split_once(" · ")?;
    let window = |part: &str| {
        part.starts_with(|char: char| char.is_ascii_digit())
            || ["Weekly", "Daily", "Monthly"].contains(&part)
    };
    Some(if window(first) { second } else { first })
}

fn ceiling_blocker(limit: &Limit, limits: &[Limit]) -> Option<String> {
    if limit.used > 0.0 || limit.severity == Severity::Exhausted {
        return None;
    }
    let my_dur = limit.duration_ms.unwrap_or(0);
    let blocker = limits
        .iter()
        .filter(|other| {
            other.severity == Severity::Exhausted
                && other.duration_ms.is_some_and(|other| other > my_dur)
                && scope(other).is_none_or(|scoped| scope(limit) == Some(scoped))
        })
        .min_by_key(|other| other.duration_ms)?;
    let label = short_label(&blocker.label, limits).to_lowercase();
    let tag = if label.contains('7') || label.contains("day") {
        "blocked by 7-day"
    } else if label.contains("week") {
        "blocked by weekly"
    } else {
        "blocked by limit"
    };
    Some(tag.to_owned())
}

fn pool_note(limit: &Limit, limits: &[Limit], fresh: bool, now: i64) -> (String, u32) {
    if !fresh {
        return ("unverified".to_owned(), YELLOW);
    }
    if limit.severity == Severity::Exhausted {
        let note = match limit.resets_at {
            Some(at) if at <= now => "reset due".to_owned(),
            Some(at) if at - now < SOON_MS => format!("in {}", format::countdown(at, now)),
            Some(at) => format!("{} · {}", weekday_time(at, now), format::countdown(at, now)),
            None => "exhausted".to_owned(),
        };
        return (note, RED);
    }
    if let Some(out) = limit.exhausts_at.filter(|at| *at > now) {
        return (format!("out {}", weekday_time(out, now)), YELLOW);
    }
    if let Some(blocked) = ceiling_blocker(limit, limits) {
        return (blocked, OVERLAY2);
    }
    match limit.resets_at {
        Some(at) if at <= now => ("reset due".to_owned(), SUBTEXT1),
        Some(at) if at - now < DAY_MS => (format!("in {}", format::countdown(at, now)), OVERLAY2),
        Some(at) if at - now <= WEEK_MS => (weekday_time(at, now), OVERLAY2),
        Some(at) => {
            let cd = format::countdown(at, now);
            let clean = cd.strip_suffix(" 0h").unwrap_or(&cd);
            (format!("{clean} left"), OVERLAY2)
        }
        None if limit.used <= 0.0 => ("starts on use".to_owned(), OVERLAY1),
        None => (String::new(), OVERLAY2),
    }
}

fn is_idle_pool(limit: &Limit, limits: &[Limit]) -> bool {
    limit.used <= 0.0
        && limit.severity == Severity::Ok
        && limit.exhausts_at.is_none()
        && ceiling_blocker(limit, limits).is_none()
}

fn build_bar(limit: &Limit, limits: &[Limit], fresh: bool, appear: bool, now: i64) -> Bar {
    let blocked = fresh && ceiling_blocker(limit, limits).is_some();
    let (note, note_color) = pool_note(limit, limits, fresh, now);
    let value_color = if !fresh || blocked {
        OVERLAY2
    } else if limit.severity == Severity::Exhausted {
        RED
    } else if limit.exhausts_at.is_some() || limit.severity == Severity::High {
        YELLOW
    } else if limit.used <= 0.0 {
        OVERLAY2
    } else {
        TEXT
    };
    Bar {
        label: short_label(&limit.label, limits).into(),
        label_color: if blocked || !fresh { OVERLAY2 } else { TEXT },
        fraction: (limit.used / 100.0).clamp(0.0, 1.0) as f32,
        ahead: limit
            .expected
            .filter(|_| fresh && limit.severity != Severity::Exhausted)
            .map(|expected| (expected / 100.0).clamp(0.0, 1.0) as f32),
        mark: fresh.then(|| format::elapsed(limit, now)).flatten(),
        color: bar_color(limit, fresh),
        value: if fresh {
            format::percent(limit.used).into()
        } else {
            format!("{}?", format::percent(limit.used)).into()
        },
        value_color,
        note: note.into(),
        note_color,
        appear,
    }
}

fn subtitle(seen: &Seen<'_>, named_twice: bool) -> String {
    let provider = seen.provider;
    let mut parts: Vec<String> = Vec::new();
    if !provider.freshness.is_fresh() {
        parts.push(
            match provider.freshness {
                crate::features::ai::state::Freshness::Cached => "cached",
                crate::features::ai::state::Freshness::Stale => "stale",
                crate::features::ai::state::Freshness::Fresh => "fresh",
            }
            .to_owned(),
        );
    }
    if !provider.plan.is_empty() {
        parts.push(capitalise(&provider.plan));
    }
    if named_twice && !provider.account.is_empty() {
        parts.push(truncate(&provider.account, 22));
    }
    parts.extend(seen.sources.iter().map(|source| source.name().to_owned()));
    parts.join(" · ")
}

fn ledger_entry(
    seen: &Seen<'_>,
    all: &[Seen<'_>],
    view: &View,
    p: &PanelCx<'_>,
    now: i64,
) -> Entry {
    let provider = seen.provider;
    let fresh = provider.freshness.is_fresh();
    let fresh_of = |limit: &Limit| provider.freshness_of(limit).is_fresh();
    let named_twice = all
        .iter()
        .filter(|other| other.provider.name == provider.name)
        .count()
        > 1;
    let account = Account::of(provider);
    let expanded = view.is_expanded(&account);
    let toggled = view.was_toggled(&account);

    let any_exhausted = provider
        .limits
        .iter()
        .any(|limit| limit.severity == Severity::Exhausted);
    let any_hot = fresh
        && provider
            .limits
            .iter()
            .any(|limit| limit.exhausts_at.is_some() || limit.severity == Severity::High);
    let accent = if !fresh {
        Some(YELLOW)
    } else if any_exhausted {
        Some(RED)
    } else if any_hot {
        Some(YELLOW)
    } else {
        None
    };
    let glyph_color = if !fresh {
        OVERLAY2
    } else if any_exhausted {
        RED
    } else {
        brand_color(provider)
    };

    let brand = provider.brand();
    let glyph = p
        .glyph(brand.glyph.0)
        .unwrap_or_else(|| brand.logo.to_path_buf());

    let mut ordered: Vec<&Limit> = provider.limits.iter().collect();
    ordered.sort_by(|a, b| pool_order(a, b));

    let all_idle = fresh
        && ordered.len() > 1
        && ordered
            .iter()
            .all(|limit| is_idle_pool(limit, &provider.limits));

    let idle_tail_count = ordered
        .iter()
        .rev()
        .take_while(|limit| is_idle_pool(limit, &provider.limits))
        .count();
    let fold_idle_tail = !all_idle && fresh && ordered.len() > 3 && idle_tail_count >= 2;

    let on_toggle = (all_idle || fold_idle_tail).then(|| {
        let toggle_account = account.clone();
        p.on_local::<Ai>(move |_, view| {
            view.toggle_account(toggle_account.clone());
        })
    });
    let (faded, bars, folded) = if ordered.is_empty() {
        let note = provider
            .credits
            .as_ref()
            .and_then(|credits| resets(credits, now))
            .unwrap_or_default();
        (
            false,
            Vec::new(),
            Some(Folded {
                label: "Saved reset credits".into(),
                value: "—".into(),
                note: note.into(),
            }),
        )
    } else if all_idle {
        if expanded {
            let bars = ordered
                .iter()
                .map(|limit| build_bar(limit, &provider.limits, fresh_of(limit), toggled, now))
                .collect();
            (false, bars, None)
        } else {
            (
                true,
                Vec::new(),
                Some(Folded {
                    label: format!("{} pools unused", ordered.len()).into(),
                    value: "0%".into(),
                    note: "idle".into(),
                }),
            )
        }
    } else if fold_idle_tail {
        let active_len = ordered.len() - idle_tail_count;
        if expanded {
            let bars = ordered
                .iter()
                .enumerate()
                .map(|(idx, limit)| {
                    build_bar(
                        limit,
                        &provider.limits,
                        fresh_of(limit),
                        toggled && idx >= active_len,
                        now,
                    )
                })
                .collect();
            (
                false,
                bars,
                Some(Folded {
                    label: format!("Hide {idle_tail_count} idle pools").into(),
                    value: "".into(),
                    note: "hide".into(),
                }),
            )
        } else {
            let bars = ordered[..active_len]
                .iter()
                .map(|limit| build_bar(limit, &provider.limits, fresh_of(limit), false, now))
                .collect();
            (
                false,
                bars,
                Some(Folded {
                    label: format!("+{idle_tail_count} idle pools").into(),
                    value: "0%".into(),
                    note: "show".into(),
                }),
            )
        }
    } else {
        let bars = ordered
            .iter()
            .map(|limit| build_bar(limit, &provider.limits, fresh_of(limit), false, now))
            .collect();
        (false, bars, None)
    };

    let mark_color = if faded { OVERLAY2 } else { glyph_color };
    let mark = Mark::Glyph(glyph, mark_color);

    let chip = (!ordered.is_empty())
        .then(|| {
            provider
                .credits
                .as_ref()
                .and_then(|credits| credit_chip(credits, now))
        })
        .flatten();
    let spendable = fresh
        && provider
            .credits
            .as_ref()
            .is_some_and(|credits| credits.next.is_some());
    let on_chip = (spendable && chip.is_some()).then(|| {
        let asked = account.clone();
        p.on_local::<Ai>(move |ai, view| {
            ai.unfail();
            view.resetting = Some(asked.clone());
        })
    });

    Entry {
        key: account.element_id().into(),
        mark,
        tint: (!faded).then_some(glyph_color),
        accent,
        faded,
        title: provider.name.clone().into(),
        subtitle: subtitle(seen, named_twice).into(),
        chip,
        on_chip,
        bars,
        folded,
        expanded,
        pick: None,
        on_toggle,
    }
}

fn in_week(at: i64, now: i64) -> f32 {
    ((at - now) as f32 / WEEK_MS as f32).clamp(0.0, 1.0)
}

fn pack_outages(mut spans: Vec<Span>) -> (Vec<Vec<Span>>, usize) {
    let total = spans.len();
    spans.sort_by(|a, b| a.from.total_cmp(&b.from).then(a.to.total_cmp(&b.to)));
    let mut lanes: Vec<Vec<Span>> = Vec::new();
    let mut ends: Vec<f32> = Vec::new();
    for span in spans {
        if let Some((idx, end)) = ends
            .iter_mut()
            .enumerate()
            .find(|(_, end)| **end + SPAN_GAP <= span.from)
        {
            *end = span.to;
            lanes[idx].push(span);
        } else if lanes.len() < MAX_SWIMLANES {
            ends.push(span.to);
            lanes.push(vec![span]);
        }
    }
    (lanes, total)
}

struct ResetCandidate {
    short_provider: String,
    /// Whose limit it is, and which: `Claude weekly`.
    limit: String,
    logo: &'static Path,
    reset: i64,
    at: f32,
    color: u32,
}

/// A limit with its provider's name before it, as a tooltip calls it.
fn limit_name(provider: &Provider, limit: &Limit) -> String {
    let window = window(limit, &provider.limits).replace(" · ", " ");
    let window = if window == "Weekly" {
        "weekly".to_owned()
    } else {
        window
    };
    format!("{} {window}", provider.brand().brand)
}

fn approx_pin_width(label: &str) -> f32 {
    22.0 + label.chars().count() as f32 * 5.0
}

fn cluster_pins(mut items: Vec<ResetCandidate>, now: i64) -> (Vec<Pin>, usize) {
    let total = items.len();
    if items.is_empty() {
        return (Vec::new(), 0);
    }
    items.sort_by_key(|item| item.reset);
    let mut groups: Vec<Vec<ResetCandidate>> = Vec::new();
    for item in items {
        match groups.last_mut() {
            Some(group) if item.at - group[0].at < PIN_CLUSTER_GAP => group.push(item),
            _ => groups.push(vec![item]),
        }
    }

    let pins = groups
        .into_iter()
        .map(|group| {
            if group.len() == 1 {
                let item = &group[0];
                let label = format!(
                    "{} · {}",
                    item.short_provider,
                    weekday_time(item.reset, now)
                );
                let tooltip = Tooltip::fact(
                    Row::new(
                        item.limit.clone(),
                        GREEN,
                        format!("Resets {}", day_time(item.reset, now)),
                    )
                    .figure(format!("in {}", format::countdown(item.reset, now)), GREEN),
                )
                .glyph(Some(item.logo), item.color);
                let width = approx_pin_width(&label);
                Pin {
                    at: item.at,
                    label: label.into(),
                    tooltip,
                    color: item.color,
                    width,
                }
            } else {
                let count = group.len();
                let first = &group[0];
                let avg_at = group.iter().map(|item| item.at).sum::<f32>() / count as f32;
                let day = weekday_short(first.reset, now);
                let label = format!("+{count} resets · {day}");
                let tooltip = Tooltip::named("Resets").rows(group.iter().map(|item| {
                    Row::new(item.limit.clone(), item.color, day_time(item.reset, now))
                        .quiet(format!("in {}", format::countdown(item.reset, now)))
                }));
                let width = approx_pin_width(&label);
                Pin {
                    at: avg_at,
                    label: label.into(),
                    tooltip,
                    color: MAUVE,
                    width,
                }
            }
        })
        .collect();

    (pins, total)
}

fn horizon(seen: &[Seen<'_>], now: i64) -> Option<Timeline> {
    let mut outages: Vec<Span> = Vec::new();
    let mut resets: Vec<ResetCandidate> = Vec::new();

    for account in seen {
        let provider = account.provider;
        let short_prov = short_provider(&provider.name);
        for limit in provider
            .limits
            .iter()
            .filter(|limit| provider.freshness_of(limit).is_fresh())
        {
            let pool = short_label(&limit.label, &provider.limits);
            if limit.severity == Severity::Exhausted {
                let Some(reset) = limit.resets_at.filter(|at| *at > now) else {
                    continue;
                };
                let resets_in_week = reset - now <= WEEK_MS;
                let when_text = if resets_in_week {
                    weekday_time(reset, now)
                } else {
                    format::countdown(reset, now)
                };
                let label = if provider.limits.len() > 2 {
                    format!("{short_prov} {pool} · {when_text}")
                } else {
                    format!("{short_prov} · {when_text}")
                };
                let tooltip = Tooltip::fact(
                    Row::new(
                        limit_name(provider, limit),
                        RED,
                        format!("Exhausted until {}", day_time(reset, now)),
                    )
                    .tinted()
                    .quiet(format!("in {}", format::countdown(reset, now))),
                )
                .glyph(Some(provider.brand().logo.as_path()), brand_color(provider));
                outages.push(Span {
                    label: label.into(),
                    tooltip,
                    from: 0.0,
                    to: in_week(reset, now),
                    color: RED,
                    start_tick: false,
                    end_dot: resets_in_week,
                });
                continue;
            }

            if let Some(out) = limit
                .exhausts_at
                .filter(|at| *at > now && *at - now < WEEK_MS)
            {
                let reset = limit
                    .resets_at
                    .filter(|at| *at > out)
                    .unwrap_or(now + WEEK_MS);
                let resets_in_week = reset - now <= WEEK_MS;
                let span_days = if resets_in_week {
                    format!("{}–{}", weekday_short(out, now), weekday_short(reset, now))
                } else {
                    format!("out {}", weekday_short(out, now))
                };
                let label = if provider.limits.len() > 1 {
                    format!("{short_prov} {pool} · {span_days}")
                } else {
                    format!("{short_prov} · {span_days}")
                };
                let tooltip = Tooltip::fact(
                    Row::new(
                        limit_name(provider, limit),
                        YELLOW,
                        format!("Runs out {}", day_time(out, now)),
                    )
                    .tinted()
                    .quiet(format!("resets {}", day_time(reset, now))),
                )
                .glyph(Some(provider.brand().logo.as_path()), brand_color(provider));
                outages.push(Span {
                    label: label.into(),
                    tooltip,
                    from: in_week(out, now),
                    to: in_week(reset, now),
                    color: YELLOW,
                    start_tick: true,
                    end_dot: resets_in_week,
                });
                continue;
            }

            let is_long = limit.duration_ms.is_none_or(|dur| dur > SHORT_MS);
            if is_long
                && limit.used > 0.0
                && let Some(reset) = limit
                    .resets_at
                    .filter(|at| *at > now && *at - now <= WEEK_MS)
            {
                resets.push(ResetCandidate {
                    short_provider: short_prov.to_owned(),
                    limit: limit_name(provider, limit),
                    logo: provider.brand().logo.as_path(),
                    reset,
                    at: in_week(reset, now),
                    color: brand_color(provider),
                });
            }
        }
    }

    if outages.is_empty() && resets.is_empty() {
        return None;
    }

    let (lanes, outage_count) = pack_outages(outages);
    let (pins, reset_count) = cluster_pins(resets, now);

    let mut summary = Vec::new();
    if outage_count > 0 {
        summary.push(plural(outage_count, "outage", "outages"));
    }
    if reset_count > 0 {
        summary.push(plural(reset_count, "reset", "resets"));
    }

    Some(Timeline {
        side: Some(Side {
            title: "Week horizon".into(),
            detail: summary.join(" · ").into(),
            striped_key: (outage_count > 0).then(|| "no quota".into()),
            dot_key: Some("reset".into()),
        }),
        lanes,
        pins,
        axis: weekday_axis(now),
    })
}

fn entry_heading(
    ai: &Ai,
    state: &State,
    providers: &[&Provider],
    count: usize,
    now: i64,
) -> String {
    let mut parts = vec![plural(count, "account", "accounts")];
    if state.refreshing {
        parts.push("refreshing…".to_owned());
        return parts.join(" · ");
    }
    let mut ages: Vec<(Source, i64, bool)> = Vec::new();
    for &source in &ai.settings.get().sources {
        let mine: Vec<&&Provider> = providers
            .iter()
            .filter(|provider| provider.source == source)
            .collect();
        if let Some(oldest) = mine.iter().map(|provider| provider.fetched_at).min() {
            let stale = mine.iter().any(|provider| !provider.freshness.is_fresh());
            ages.push((source, oldest, stale));
        }
    }
    if ages.iter().any(|(_, _, stale)| *stale) {
        parts.push("stale".to_owned());
    } else if let Some(oldest) = ages.iter().map(|(_, oldest, _)| *oldest).min() {
        parts.push(format!("updated {}", format::ago(oldest, now)));
    }
    parts.join(" · ")
}

/// What spending `grant` does to each window it clears that the account shows.
fn reset_changes(grant: &Grant, limits: &[Limit]) -> Vec<Change> {
    grant
        .clears
        .iter()
        .filter_map(|window| limits.iter().find(|limit| limit.id == *window))
        .map(|limit| Change {
            label: short_label(&limit.label, limits).into(),
            fraction: (limit.used / 100.0).clamp(0.0, 1.0) as f32,
            color: bar_color(limit, true),
            from: format::percent(limit.used).into(),
            to: format::percent(0.0).into(),
            to_color: GREEN,
        })
        .collect()
}

fn reset_detail(grant: &Grant) -> String {
    let expiry = grant
        .expires_at
        .and_then(format::day)
        .map(|day| format!("Expires {day} · can't be undone"));
    format!(
        "{}\n{}",
        grant.label,
        expiry.unwrap_or_else(|| "Can't be undone".to_owned())
    )
}

fn reset_prompt(state: &State, view: &View, p: &PanelCx<'_>) -> Option<Block> {
    let asked = view.resetting.as_ref()?;
    let provider = state
        .providers
        .iter()
        .find(|provider| asked.matches(provider))?;
    let grant = provider.credits.as_ref()?.next.as_ref()?;
    let busy = state.redeem.busy;
    let id = provider.id.clone();
    Some(Block::Prompt(PromptView {
        title: "Use saved reset?".into(),
        detail: reset_detail(grant).into(),
        changes: reset_changes(grant, &provider.limits),
        busy,
        field: None,
        reveal: None,
        code: None,
        confirm: Some((
            if busy { "Using…" } else { "Use reset" }.into(),
            p.call(move |ai: &Ai| ai.redeem(id.clone())),
        )),
        error: state
            .redeem
            .failed
            .as_ref()
            .map(|error| format!("{}.", capitalise(error)).into()),
        on_cancel: p.on_local::<Ai>(|ai, view| {
            ai.unfail();
            view.resetting = None;
        }),
    }))
}

pub(in crate::features::ai) fn blocks(
    ai: &Ai,
    state: &State,
    view: &View,
    p: &PanelCx<'_>,
    now: i64,
) -> Vec<Block> {
    let providers = view.ordered(state);
    let mut blocks = Vec::new();
    if ai.settings.get().sources.is_empty() {
        blocks.push(Block::empty_panel(
            p.glyph("ai-usage"),
            "Usage sources are off",
            "Enable Claude Code, agy or Codex in features.ai settings to show quotas.",
        ));
        return blocks;
    }
    if providers.is_empty() {
        let (title, text) = if state.refreshing {
            ("Fetching quotas…", "")
        } else if state.attempted_at.is_none() {
            ("No usage data yet", "Select Refresh to fetch quotas.")
        } else {
            ("No usage data", "None of the sources reported any.")
        };
        blocks.push(Block::empty_panel(p.glyph("ai-usage"), title, text));
    } else {
        let seen = accounts(&providers);
        let heading = entry_heading(ai, state, &providers, seen.len(), now);
        let entries = seen
            .iter()
            .map(|account| ledger_entry(account, &seen, view, p, now))
            .collect();
        blocks.push(Block::Card(
            None,
            card::Size::Full,
            vec![Block::Ledger(Ledger {
                columns: Some(Columns {
                    entry: heading.into(),
                    label: "Pool".into(),
                    bar: "Pace".into(),
                    mark_key: Some("elapsed".into()),
                    ahead_key: Some("forecast".into()),
                    value: "Used".into(),
                    note: "Reset / forecast".into(),
                }),
                chevron: p.glyph("ai-chevron"),
                entries,
                compact: false,
            })],
        ));
        if let Some(week) = horizon(&seen, now) {
            blocks.push(Block::Card(
                None,
                card::Size::Full,
                vec![Block::Timeline(week)],
            ));
        }
    }

    if !state.issues.is_empty() {
        let mut issue_blocks = Vec::new();
        for issue in state.issues.iter() {
            let account = if issue.account.is_empty() {
                issue.source.name().to_owned()
            } else {
                format!("{} · {}", issue.source.name(), issue.account)
            };
            issue_blocks.push(Block::Text(Text::new(
                Tone::Body,
                format!("{account}: {}", issue.message),
            )));
        }
        blocks.push(Block::Card(
            Some("Refresh issues".into()),
            card::Size::Full,
            issue_blocks,
        ));
    }
    blocks.extend(reset_prompt(state, view, p));
    blocks
}

#[cfg(test)]
#[path = "overview_test.rs"]
mod tests;
