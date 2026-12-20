//! How many tokens today took, with a bar for each of the last 7 days.

use codez_backend::domain::SessionInfo;
use gpui_kit::{Context, FontWeight, div, prelude::*, px};

use super::{Sidebar, clock::Clock, pressed};
use crate::{
    app::Route,
    features::usage::state::tokens,
    theme::{TextStyles, colors, radius},
    ui,
};

const DAYS: usize = 7;
const BAR_HEIGHT: f32 = 14.0;

/// The backend keeps only totals per session, so the whole usage of a session counts on the day it
/// was last used.
#[derive(Debug, Default, PartialEq)]
pub struct DayTokens {
    /// Tokens in and out, the oldest day first and today last.
    pub per_day: [u64; DAYS],
}

impl DayTokens {
    pub fn of(sessions: &[SessionInfo], clock: Clock) -> Self {
        let mut used = Self::default();
        for session in sessions {
            // A session from "the future", after the clock or the time zone changed, counts as today, as
            // in the usage.
            let days_ago = clock.days_ago(session.updated_at).max(0);
            if days_ago < DAYS as i64 {
                let usage = &session.usage;
                used.per_day[DAYS - 1 - days_ago as usize] += usage.input_tokens + usage.output_tokens;
            }
        }
        used
    }

    pub fn today(&self) -> u64 {
        self.per_day[DAYS - 1]
    }

    /// The height of each bar, where 1 is the busiest day.
    fn bars(&self) -> [f64; DAYS] {
        let highest = self.per_day.into_iter().max().unwrap_or(0).max(1) as f64;
        self.per_day.map(|tokens| tokens as f64 / highest)
    }
}

impl Sidebar {
    /// A click shows the usage page.
    pub(super) fn usage_card(&self, clock: Clock, cx: &Context<Self>) -> impl IntoElement + use<> {
        let app = self.app.read(cx);
        let used = DayTokens::of(&app.sessions, clock);
        let colors = colors(cx);
        let (hovered, pressed) = (colors.on_shell, pressed(colors.on_shell));
        let bars = used.bars().into_iter().enumerate().map(|(day, share)| {
            let color = if day == DAYS - 1 { colors.ember } else { colors.past_day };
            // A day without use still shows a short bar.
            let height = BAR_HEIGHT * (share as f32).max(0.12);
            div().flex_1().h(px(height)).rounded(px(1.5)).bg(color)
        });
        div()
            .id("usage-card")
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(32.0))
            .px(px(8.0))
            .rounded(radius::ROW)
            .cursor_pointer()
            .when(app.route == Route::Usage, |card| card.bg(hovered))
            .hover(move |card| card.bg(hovered))
            .active(move |card| card.bg(pressed))
            .tooltip(ui::tooltip("Tokens used today. Click to see your usage"))
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.show(Route::Usage, cx));
            }))
            .child(div().flex().items_end().gap(px(2.0)).w(px(44.0)).h(px(BAR_HEIGHT)).children(bars))
            .child(
                div()
                    .text_caption()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{} tokens today", tokens(used.today()))),
            )
    }
}
