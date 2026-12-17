//! The sidebar of the settings.

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, MouseButton, Stateful,
    component::{input::Input, tooltip::Tooltip},
    div,
    prelude::*,
    px, white,
};

use super::{
    SettingsView,
    state::{GROUPS, Page},
};
use crate::{
    app::Route,
    features::sidebar::{quiet_text, search_box},
    preferences::ThemeChoice,
    theme::{TextStyles, colors, radius, tokens::tile},
    title_bar::WindowTop,
    ui::{self, IconName, color_tile, icon, round_button, title},
    workspace::{GAP, SIDEBAR_WIDTH},
};

/// From the right end of a row to the page.
const REACH: f32 = 2.0 * GAP;

impl SettingsView {
    pub(super) fn nav(&self, pages: &[Page], top: WindowTop, cx: &Context<Self>) -> impl IntoElement {
        let in_view = self.page_in_view(pages);
        let groups = GROUPS.into_iter().filter_map(|members| {
            let shown = members.iter().filter(|page| pages.contains(page));
            let items: Vec<_> = shown.map(|page| self.nav_item(*page, in_view == Some(*page), cx)).collect();
            (!items.is_empty()).then(|| div().flex().flex_col().flex_none().gap(px(1.0)).children(items))
        });
        let list = div()
            .id("settings-nav")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(14.0))
            .pt(px(16.0))
            // As wide as the gap before the page, because what is outside of the list is cut off.
            .mr(px(-REACH))
            .pr(px(REACH))
            .overflow_y_scroll()
            .child(ui::bubble())
            .children(groups);
        let nav = div()
            .flex()
            .flex_col()
            .size_full()
            .px(px(GAP))
            .child(self.header(cx))
            .child(self.search_field(cx))
            .child(list);
        // The gap is outside of what scrolls.
        div().flex_none().w(px(SIDEBAR_WIDTH)).h_full().pt(top.sidebar_gap()).child(nav)
    }

    /// For a narrow window: no list of pages, so that the sheet has room.
    pub(super) fn compact_nav(&self, top: WindowTop, cx: &Context<Self>) -> impl IntoElement {
        let search = div().flex_1().max_w(px(280.0)).child(self.search_field(cx));
        let nav = div().flex().flex_none().items_center().justify_between();
        nav.when(top == WindowTop::Buttons, |nav| nav.h(px(44.0)).pl(top.buttons_end() - px(8.0)))
            .child(div().flex().items_center().gap(px(8.0)).child(self.back(cx)).child(settings_title()))
            .child(search)
    }

    fn header(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .pl(px(2.0))
            .pr(px(6.0))
            .pb(px(14.0))
            .child(self.back(cx))
            .child(settings_title())
    }

    fn back(&self, cx: &Context<Self>) -> impl IntoElement {
        round_button("back", IconName::ChevronLeft, cx)
            .tooltip(|window, cx| Tooltip::new("Back to the chats (Esc)").build(window, cx))
            .on_mouse_down(MouseButton::Left, ui::take_press)
            .on_click(cx.listener(|view, _, _, cx| {
                view.app.update(cx, |app, cx| app.show(Route::Session, cx));
            }))
    }

    fn search_field(&self, cx: &Context<Self>) -> impl IntoElement {
        let input = Input::new(&self.search_input).appearance(false).cleanable(true).text_ui().px_0();
        search_box(cx).flex_none().child(div().flex_1().min_w_0().child(input))
    }

    fn nav_item(&self, page: Page, is_selected: bool, cx: &Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        let hovered = colors.on_shell;
        div()
            .id(page.title())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.0))
            .h(px(32.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .rounded(radius::ROW)
            .text_ui()
            .cursor_pointer()
            .map(|item| match is_selected {
                true => item.font_weight(FontWeight::SEMIBOLD).child(ui::bubble_place(page.title(), REACH)),
                false => item.hover(move |item| item.bg(hovered)),
            })
            .on_click(cx.listener(move |view, _, _, cx| view.jump_to(page, cx)))
            .child(page_tile(page))
            .child(div().relative().flex_1().min_w_0().truncate().child(page.title()))
            .children(self.nav_detail(page, cx))
    }

    /// The small fact at the end of an item, or a red dot if the page needs the user.
    fn nav_detail(&self, page: Page, cx: &Context<Self>) -> Option<AnyElement> {
        let app = self.app.read(cx);
        let fact = match page {
            Page::Providers => {
                let dot = div().relative().flex_none().size(px(7.0)).rounded_full().bg(colors(cx).stop_text);
                return (!app.rejected.is_empty()).then(|| dot.into_any_element());
            }
            Page::Appearance => theme_label(app.preferences.theme).into(),
            Page::Data => self.storage?.size(),
            Page::About => env!("CARGO_PKG_VERSION").into(),
            Page::Agent | Page::Models | Page::Shortcuts => return None,
        };
        Some(quiet_text(fact, cx).relative().into_any_element())
    }
}

fn settings_title() -> impl IntoElement {
    title("Settings", 17.0, FontWeight::SEMIBOLD, -0.01)
}

pub(super) fn theme_label(theme: ThemeChoice) -> &'static str {
    match theme {
        ThemeChoice::Light => "Light",
        ThemeChoice::Dark => "Dark",
        ThemeChoice::System => "System",
    }
}

fn page_tile(page: Page) -> impl IntoElement {
    let (color, name) = match page {
        Page::Providers => (tile::BLUE, IconName::Key),
        Page::Models => (tile::PURPLE, IconName::Chip),
        Page::Agent => (tile::GRAPHITE, IconName::Prompt),
        Page::Appearance => (tile::INDIGO, IconName::Contrast),
        Page::Shortcuts => (tile::GREY, IconName::Keyboard),
        Page::Data => (tile::GREEN, IconName::Database),
        Page::About => (tile::EMBER, IconName::Z),
    };
    color_tile(color, 20.0).relative().child(icon(name, 12.0, white()))
}
