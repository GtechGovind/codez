//! The sidebar of the settings.

use crate::theme::tokens::scaled;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, Hsla, MouseButton, Stateful, component::input::Input, div,
    prelude::*, px, white,
};

use super::{
    SettingsView,
    state::{GROUPS, Page},
};
use crate::{
    app::Route,
    features::sidebar::{quiet_text, search_box},
    preferences::ThemeChoice,
    theme::{TextStyles, colors, tokens::tile},
    title_bar::WindowTop,
    ui::{self, IconName, color_tile, icon, round_button, title},
    workspace::{GAP, SIDEBAR_WIDTH, fade_in},
};

impl SettingsView {
    pub(super) fn nav(&self, pages: &[Page], top: WindowTop, cx: &Context<Self>) -> impl IntoElement {
        let in_view = self.page_in_view(pages);
        let groups = GROUPS.into_iter().filter_map(|members| {
            let shown = members.iter().filter(|page| pages.contains(page)).enumerate();
            let item =
                |(place, page): (usize, &Page)| self.nav_item(*page, place == 0, in_view == Some(*page), cx);
            let items: Vec<_> = shown.map(item).collect();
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
            .overflow_y_scroll()
            .child(ui::thread())
            .children(groups);
        let nav = div()
            .flex()
            .flex_col()
            .size_full()
            .px(px(GAP))
            .child(self.header(cx))
            .child(self.search_field(cx))
            .child(list);
        // With large text it grows, so that no page's name is cut. The gap is outside of what scrolls.
        let growth = (self.app.read(cx).preferences.text_size / 16.0).max(1.0);
        div()
            .flex_none()
            .w(px(SIDEBAR_WIDTH * growth))
            .h_full()
            .pt(top.sidebar_gap())
            .child(fade_in("settings-nav", nav))
    }

    /// For a narrow window: no list of pages, so that the sheet has room.
    pub(super) fn compact_nav(&self, top: WindowTop, cx: &Context<Self>) -> impl IntoElement {
        let search = div().flex_1().max_w(px(280.0)).child(self.search_field(cx));
        let nav = div().flex().flex_none().items_center().justify_between().gap(px(12.0));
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
            .tooltip(ui::tooltip("Back to the chats (Esc)"))
            .on_mouse_down(MouseButton::Left, ui::take_press)
            .on_click(cx.listener(|view, _, _, cx| {
                view.app.update(cx, |app, cx| app.show(Route::Session, cx));
            }))
    }

    fn search_field(&self, cx: &Context<Self>) -> impl IntoElement {
        let input = Input::new(&self.search_input).appearance(false).cleanable(true).text_ui().px_0();
        let Hsla { a: strength, .. } = colors(cx).on_shell;
        let hovered = Hsla { a: 1.6 * strength, ..colors(cx).on_shell };
        let ring = div().absolute().inset_0().rounded(px(9.0)).border_1();
        let ring = ring.border_color(colors(cx).accent.opacity(self.search_focus));
        search_box(cx)
            .relative()
            .flex_none()
            .hover(move |field| field.bg(hovered))
            .child(div().flex_1().min_w_0().child(input))
            .child(ring)
    }

    /// `is_first`: the line of its group starts here.
    fn nav_item(&self, page: Page, is_first: bool, is_selected: bool, cx: &Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        let hovered = colors.ink;
        let open = is_selected.then(|| (page.title().into(), colors.ink));
        let on_line = if is_first { ui::thread_start(open) } else { ui::thread_stop(open) };
        div()
            .id(page.title())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.0))
            .h(scaled(32.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .text_ui()
            .cursor_pointer()
            .active(|item| item.opacity(0.7))
            .map(|item| match is_selected {
                true => item.font_weight(FontWeight::SEMIBOLD),
                false => item.text_color(colors.quiet).hover(move |item| item.text_color(hovered)),
            })
            .on_click(cx.listener(move |view, _, _, cx| view.jump_to(page, cx)))
            .child(page_tile(page).child(on_line))
            .child(div().flex_1().min_w_0().truncate().child(page.title()))
            .children(self.nav_detail(page, cx))
    }

    /// The small fact at the end of an item, or a red dot if the page needs the user.
    fn nav_detail(&self, page: Page, cx: &Context<Self>) -> Option<AnyElement> {
        let app = self.app.read(cx);
        // With large text the page's name needs the room more.
        let has_room = app.preferences.text_size <= 16.0;
        let fact = match page {
            Page::Providers => {
                let dot = div().flex_none().size(px(7.0)).rounded_full().bg(colors(cx).stop_text);
                return (!app.rejected.is_empty()).then(|| dot.into_any_element());
            }
            Page::Appearance => theme_label(app.preferences.theme).into(),
            Page::Data => self.storage?.size(),
            Page::About => env!("CARGO_PKG_VERSION").into(),
            Page::Agent | Page::Models | Page::Shortcuts => return None,
        };
        has_room.then(|| quiet_text(fact, cx).into_any_element())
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

fn page_tile(page: Page) -> Div {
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
