//! The sidebar of the settings.

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, Hsla, MouseButton, Svg, component::input::Input, div,
    linear_color_stop, linear_gradient, prelude::*, px, rgb, svg, white,
};

use super::{
    SettingsView,
    state::{GROUPS, KeyStatus, Page, count, key_status},
};
use crate::{
    app::Route,
    assets::LOGO,
    models::{OLLAMA, providers},
    preferences::ThemeChoice,
    theme::{
        TextStyles, colors, radius,
        tokens::{low_shadow, scaled},
    },
    title_bar::WindowTop,
    ui::{self, IconName, icon},
};

impl SettingsView {
    pub(super) fn nav(&self, pages: &[Page], top: WindowTop, cx: &Context<Self>) -> impl IntoElement {
        let in_view = self.page_in_view(pages);
        let groups = GROUPS.into_iter().filter_map(|(title, members)| {
            let shown = members.iter().filter(|page| pages.contains(page));
            let items: Vec<_> = shown.map(|page| self.nav_item(*page, in_view == Some(*page), cx)).collect();
            let title = div()
                .px(px(18.0))
                .pt(px(12.0))
                .pb(px(4.0))
                .text_size(scaled(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors(cx).secondary)
                .child(title);
            (!items.is_empty()).then(|| div().flex_none().child(title).children(items))
        });
        let nav = div()
            .id("settings-nav")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .child(self.back(cx))
            .child(div().flex_none().px(px(10.0)).py(px(8.0)).child(self.search_field(cx)))
            .child(self.codez_card(cx))
            .children(groups);
        // The gap is outside of what scrolls.
        div().flex_none().w(px(254.0)).h_full().pt(top.sidebar_gap()).child(nav)
    }

    /// For a narrow window: no list of pages, so that the sheet has room.
    pub(super) fn compact_nav(&self, top: WindowTop, cx: &Context<Self>) -> impl IntoElement {
        let search = div().flex_1().max_w(px(280.0)).child(self.search_field(cx));
        let nav = div().flex().flex_none().items_center().justify_between();
        nav.when(top == WindowTop::Buttons, |nav| nav.h(px(44.0)).pl(top.buttons_end() - px(22.0)))
            .child(self.back(cx))
            .child(search)
    }

    fn back(&self, cx: &Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let ink = colors.ink;
        div()
            .id("back")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .h(px(32.0))
            .px(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.secondary)
            .cursor_pointer()
            .hover(move |back| back.text_color(ink))
            .on_mouse_down(MouseButton::Left, ui::take_press)
            .on_click(cx.listener(|view, _, _, cx| {
                view.app.update(cx, |app, cx| app.show(Route::Session, cx));
            }))
            .child(icon(IconName::ChevronLeft, 14.0, colors.secondary))
            .child("Back to sessions")
    }

    fn search_field(&self, cx: &Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let input = Input::new(&self.search_input).appearance(false).cleanable(true).text_ui().prefix(icon(
            IconName::Search,
            14.0,
            colors.secondary,
        ));
        div().rounded(radius::ROW).bg(colors.ink.opacity(0.06)).child(input)
    }

    fn codez_card(&self, cx: &Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let ready = self.ready_providers(cx);
        let status = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_caption()
            .text_color(colors.secondary)
            .child(ui::dot((ready > 0).then_some(colors.done), cx))
            .child(format!("{} ready", count(ready, "provider")));
        let name = div().font_weight(FontWeight::SEMIBOLD).child("Codez");
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .mx(px(10.0))
            .my(px(4.0))
            .p(px(12.0))
            .rounded(radius::GROUP)
            .bg(colors.sheet)
            .shadow(low_shadow())
            .child(ui::logo(px(40.0), cx))
            .child(div().flex().flex_col().child(name).child(status))
    }

    fn nav_item(&self, page: Page, is_selected: bool, cx: &Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let (text, secondary) = match is_selected {
            true => (colors.on_accent, colors.on_accent.opacity(0.8)),
            false => (colors.ink, colors.secondary),
        };
        let hovered = colors.ink.opacity(0.05);
        div()
            .id(page.title())
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(38.0))
            .mx(px(6.0))
            .my(px(1.0))
            .px(px(8.0))
            .rounded(px(10.0))
            .text_color(text)
            .cursor_pointer()
            .map(|item| match is_selected {
                true => item.bg(colors.accent).font_weight(FontWeight::MEDIUM),
                false => item.hover(move |item| item.bg(hovered)),
            })
            .on_click(cx.listener(move |view, _, _, cx| view.jump_to(page, cx)))
            .child(tile(page))
            .child(div().flex_1().min_w_0().truncate().child(page.title()))
            .children(self.nav_detail(page, text, secondary, cx))
    }

    /// The small fact at the end of an item.
    fn nav_detail(&self, page: Page, text: Hsla, secondary: Hsla, cx: &Context<Self>) -> Option<AnyElement> {
        let fact = match page {
            Page::Providers => {
                return Some(number_in_circle(self.ready_providers(cx), text).into_any_element());
            }
            Page::Appearance => theme_label(self.app.read(cx).preferences.theme).into(),
            Page::Data => self.storage?.size(),
            Page::About => env!("CARGO_PKG_VERSION").into(),
            Page::Agent | Page::Models | Page::Shortcuts => return None,
        };
        Some(div().text_caption().text_color(secondary).child(fact).into_any_element())
    }

    fn ready_providers(&self, cx: &Context<Self>) -> u64 {
        let app = self.app.read(cx);
        let is_connected = |provider: &_| {
            key_status(*provider, app.connected.as_ref(), &app.rejected) == KeyStatus::Connected
        };
        providers().filter(is_connected).count() as u64 + u64::from(app.is_connected(OLLAMA))
    }
}

pub(super) fn theme_label(theme: ThemeChoice) -> &'static str {
    match theme {
        ThemeChoice::Light => "Light",
        ThemeChoice::Dark => "Dark",
        ThemeChoice::System => "System",
    }
}

fn number_in_circle(number: u64, text: Hsla) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.0))
        .rounded_full()
        .bg(text.opacity(0.12))
        .text_size(scaled(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .child(number.to_string())
}

/// A white icon on a gradient. Its colours are used nowhere else, and are the same in both themes.
fn tile(page: Page) -> Div {
    let white_icon = |name| icon(name, 15.0, white());
    let (top, bottom, sign): (u32, u32, Svg) = match page {
        Page::Providers => (0x4A95FF, 0x0A66D8, white_icon(IconName::KeyRound)),
        Page::Models => (0xA485F2, 0x6A3DC4, white_icon(IconName::Cpu)),
        Page::Agent => (0x5A5A5E, 0x2B2B2E, white_icon(IconName::Terminal)),
        Page::Appearance => (0x5E6AFF, 0x393EC9, white_icon(IconName::Contrast)),
        Page::Shortcuts => (0x98989E, 0x58585C, white_icon(IconName::Keyboard)),
        Page::Data => (0x3CC57A, 0x1F9D55, white_icon(IconName::Database)),
        Page::About => (0xFF7B55, 0xF2542D, svg().size(px(17.0)).path(LOGO).text_color(white())),
    };
    let gradient =
        linear_gradient(180.0, linear_color_stop(rgb(top), 0.0), linear_color_stop(rgb(bottom), 1.0));
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.0))
        .rounded(px(7.0))
        .bg(gradient)
        .child(sign)
}
