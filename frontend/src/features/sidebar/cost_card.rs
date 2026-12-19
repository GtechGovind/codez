//! What today cost, with a bar for each of the last 7 days.

use codez_backend::domain::SessionInfo;
use gpui_kit::{Context, FontWeight, div, prelude::*, px};

use super::{Sidebar, clock::Clock, pressed};
use crate::{
    app::Route,
    features::usage::state::{dollars, is_free},
    theme::{TextStyles, colors, radius},
    ui,
};

const DAYS: usize = 7;
const BAR_HEIGHT: f32 = 14.0;

/// The backend keeps only totals per session, so the whole usage of a session counts on the day it
/// was last used.
#[derive(Debug, Default, PartialEq)]
pub struct Costs {
    /// In dollars, the oldest day first and today last. A session without a known price adds 0.
    pub per_day: [f64; DAYS],
    /// There were sessions in these days, all with local models.
    pub is_free: bool,
}

impl Costs {
    pub fn of(sessions: &[SessionInfo], clock: Clock) -> Self {
        let mut costs = Self::default();
        let mut has_sessions = false;
        let mut all_free = true;
        for session in sessions {
            // A session from "the future", after the clock or the time zone changed, counts as today, as
            // in the usage.
            let days_ago = clock.days_ago(session.updated_at).max(0);
            if days_ago >= DAYS as i64 {
                continue;
            }
            costs.per_day[DAYS - 1 - days_ago as usize] += session.usage.cost_usd.unwrap_or(0.0);
            has_sessions = true;
            all_free &= is_free(session);
        }
        costs.is_free = has_sessions && all_free;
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
}

impl Sidebar {
    /// A click shows the usage page.
    pub(super) fn costs(&self, clock: Clock, cx: &Context<Self>) -> impl IntoElement + use<> {
        let app = self.app.read(cx);
        let costs = Costs::of(&app.sessions, clock);
        let colors = colors(cx);
        let (hovered, pressed) = (colors.on_shell, pressed(colors.on_shell));
        let bars = costs.bars().into_iter().enumerate().map(|(day, share)| {
            let color = if day == DAYS - 1 { colors.ember } else { colors.past_day };
            // A day without cost still shows a short bar.
            let height = BAR_HEIGHT * (share as f32).max(0.12);
            div().flex_1().h(px(height)).rounded(px(1.5)).bg(color)
        });
        div()
            .id("costs")
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(32.0))
            .px(px(8.0))
            .rounded(radius::ROW)
            .cursor_pointer()
            .when(app.route == Route::Usage, |costs| costs.bg(hovered))
            .hover(move |costs| costs.bg(hovered))
            .active(move |costs| costs.bg(pressed))
            .tooltip(ui::tooltip("Cost today. Click to see your usage"))
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.show(Route::Usage, cx));
            }))
            .when(!costs.is_free, |card| {
                card.child(div().flex().items_end().gap(px(2.0)).w(px(44.0)).h(px(BAR_HEIGHT)).children(bars))
            })
            .child(div().text_caption().font_weight(FontWeight::SEMIBOLD).child(if costs.is_free {
                "Free".into()
            } else {
                dollars(costs.today())
            }))
    }
}
