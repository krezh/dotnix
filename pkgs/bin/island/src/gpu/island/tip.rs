use std::time::Instant;

use super::{sizes::RETIP_EVERY, state::Island};
use crate::{
    components::{
        card,
        chart::{self, Phase},
    },
    gpu::renderer::inside,
    panel::SharedString,
    tooltip::Tooltip,
};

impl Island {
    /// What the chart under `at` says there.
    fn chart_reading(&self, at: (f32, f32)) -> Option<SharedString> {
        let local = self.in_panel(at);
        let chart = self
            .active_built()?
            .charts
            .iter()
            .find(|chart| inside(chart.rect, local))?;
        let across = (local.0 - chart.rect[0]) / chart.rect[2].max(1.0);
        let phase = chart.phase.map_or(1.0, Phase::now).clamp(0.0, 1.0);
        let words = chart::text(&chart.series, card::SLOTS, phase, across);
        (!words.is_empty()).then(|| words.into())
    }

    /// The tooltip of whatever is at `at`, and whether it reads off a chart.
    pub(super) fn tip_at(&self, at: (f32, f32)) -> (Option<Tooltip>, bool) {
        let chrome = self
            .chrome
            .iter()
            .find(|hit| inside(hit.rect, at) && !hit.tip.is_empty())
            .map(|hit| Tooltip::text(hit.tip));
        let panel = self.active_built().and_then(|built| {
            let local = self.in_panel(at);
            built
                .answering(local, |hit| hit.tip.is_some())
                .and_then(|hit| hit.tip.clone())
                .map(Tooltip::Text)
        });
        let read = self.chart_reading(at).map(Tooltip::Text);
        let charted = chrome.is_none() && panel.is_none() && read.is_some();
        let icon = self
            .menu
            .as_ref()
            .filter(|menu| menu.is_open())
            .and_then(|menu| menu.tip_at(at))
            .map(Tooltip::text);
        let tip = chrome
            .or(panel)
            .or(icon)
            .or(read)
            .or_else(|| self.answer_at(at, |hit| hit.tip.clone()));
        (tip, charted)
    }

    /// A shown tooltip keeps up with what it is for, as a widget's value or a chart changes.
    pub(super) fn retip(&mut self) {
        let Some(tip) = &mut self.tip else {
            return;
        };
        if tip.rechecked.elapsed() < RETIP_EVERY {
            tip.behind = true;
            return;
        }
        tip.behind = false;
        tip.rechecked = Instant::now();
        let at = tip.at;
        if let (Some(text), charted) = self.tip_at(at)
            && let Some(tip) = &mut self.tip
            && tip.text != text
        {
            tip.text = text;
            tip.charted = charted;
        }
    }
}
