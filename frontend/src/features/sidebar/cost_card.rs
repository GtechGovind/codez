//! What today cost, with a bar for each of the last 7 days.

use codez_backend::domain::SessionInfo;
use gpui_kit::{Context, FontWeight, div, prelude::*, px};

use super::{Sidebar, clock::Clock, hairline};
use crate::{
    app::Route,
    theme::{TextStyles, colors, radius, tokens::scaled},
};

const DAYS: usize = 7;
const BAR_HEIGHT: f32 = 18.0;

/// The backend keeps only totals per session, so the whole usage of a session counts on the day it
/// was last used.
#[derive(Debug, Default, PartialEq)]
pub struct Costs {
    /// In dollars, the oldest day first and today last. A session without a known price adds 0.
    pub per_day: [f64; DAYS],
    pub tokens_today: u64,
    pub sessions_today: usize,
}

impl Costs {
    pub fn of(sessions: &[SessionInfo], clock: Clock) -> Self {
        let mut costs = Self::default();
        for session in sessions {
            let days_ago = clock.days_ago(session.updated_at);
            if !(0..DAYS as i64).contains(&days_ago) {
                continue;
            }
            costs.per_day[DAYS - 1 - days_ago as usize] += session.usage.cost_usd.unwrap_or(0.0);
            if days_ago == 0 {
                costs.tokens_today += session.usage.input_tokens + session.usage.output_tokens;
                costs.sessions_today += 1;
            }
        }
        costs
    }

    pub fn today(&self) -> f64 {
        self.per_day[DAYS - 1]
    }

    /// The height of each bar, where 1 is the most expensive day.
    fn bars(&self) -> [f64; DAYS] {
        let highest = self.per_day.into_iter().fold(0.0, f64::max);
        self.per_day.map(|cost| if highest > 0.0 { cost / highest } else { 0.0 })
    }

    /// `1.2M tokens · 3 sessions`
    pub fn summary(&self) -> String {
        let tokens = match self.tokens_today {
            tokens if tokens < 1_000 => tokens.to_string(),
            tokens if tokens < 999_500 => format!("{:.0}k", tokens as f64 / 1e3),
            tokens => format!("{:.1}M", tokens as f64 / 1e6),
        };
        let plural = if self.sessions_today == 1 { "" } else { "s" };
        format!("{tokens} tokens · {} session{plural}", self.sessions_today)
    }
}

impl Sidebar {
    /// A click shows the usage page.
    pub(super) fn cost_card(&self, clock: Clock, cx: &Context<Self>) -> impl IntoElement + use<> {
        let app = self.app.read(cx);
        let costs = Costs::of(&app.sessions, clock);
        let colors = colors(cx);
        let is_selected = app.route == Route::Usage;

        let today = div()
            .flex()
            .justify_between()
            .child(div().text_caption().text_color(colors.secondary).child("Today"))
            .child(div().text_ui().font_weight(FontWeight::SEMIBOLD).child(format!("${:.2}", costs.today())));
        let bars = costs.bars().into_iter().enumerate().map(|(day, share)| {
            let color = if day == DAYS - 1 { colors.ember } else { colors.line };
            // A day without cost still shows a thin line.
            let height = (BAR_HEIGHT * share as f32).max(1.0);
            div().flex_1().h(px(height)).rounded(px(2.0)).bg(color)
        });

        div()
            .id("costs")
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(12.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(hairline(cx))
            .bg(if is_selected { hairline(cx) } else { colors.sheet })
            .cursor_pointer()
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.show(Route::Usage, cx));
            }))
            .child(today)
            .child(div().flex().items_end().gap(px(3.0)).h(px(BAR_HEIGHT)).children(bars))
            .child(div().text_size(scaled(12.0)).text_color(colors.secondary).child(costs.summary()))
    }
}
