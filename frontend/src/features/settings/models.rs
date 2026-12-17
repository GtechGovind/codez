//! Models and prices: the default model, and what the cost estimates are made of.

use gpui_kit::{AnyElement, Context, Div, FontWeight, component::select::Select, div, prelude::*, px};

use super::{
    SettingsView,
    more::soon_link,
    state::{DEFAULT_EFFORT, DEFAULT_MODEL, Field, PRICES},
};
use crate::{
    models::{MODELS, Model, price},
    theme::{TextStyles, colors},
    ui::{self, coming_soon, later_badge},
};

impl SettingsView {
    pub(super) fn models(&self, cx: &Context<Self>) -> Div {
        let secondary = colors(cx).secondary;
        let per_folder = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_caption()
            .text_color(secondary)
            .child("Each folder remembers its last model")
            .child(later_badge(cx));
        let model = div().flex_none().w(px(170.0)).child(Select::new(&self.model).h(px(30.0)).text_ui());
        let rows = vec![
            self.row(DEFAULT_MODEL, Some(per_folder), model, cx).into_any_element(),
            self.row(DEFAULT_EFFORT, None, effort(cx), cx).into_any_element(),
            self.field_row(Field::Endpoint, cx),
            self.row(PRICES, None, soon_link("edit-prices", "Edit prices"), cx).into_any_element(),
        ];
        let about_prices = "Dollars per million tokens. Used only for the cost estimates you see. \
                            Long contexts can cost more.";
        div()
            .child(ui::group(rows, cx))
            .child(div().text_caption().text_color(secondary).child(about_prices))
            .child(price_table(cx))
            .child(div().flex().child(soon_link("add-price", "Add a model price")))
    }
}

/// None is selected: the backend does not tell which effort a model uses.
fn effort(cx: &Context<SettingsView>) -> impl IntoElement {
    const NONE: usize = usize::MAX;
    let levels = ["Low", "Medium", "High", "Max"].map(Into::into).to_vec();
    coming_soon("effort", ui::segmented("effort-levels", levels, NONE, |_, _, _| {}, cx)).flex_none()
}

fn price_table(cx: &Context<SettingsView>) -> Div {
    let head = price_row("Model", ["Input", "Output", "Cached input"].map(Into::into));
    let head = head.text_caption().text_color(colors(cx).secondary).into_any_element();
    ui::group([head].into_iter().chain(MODELS.iter().map(model_prices)).collect(), cx)
}

fn model_prices(model: &Model) -> AnyElement {
    let prices = match price(model.name) {
        Some(price) => [price.input, price.output, price.cached].map(|dollars| format!("{dollars:.2}")),
        None => ["–"; 3].map(Into::into),
    };
    price_row(model.label, prices).into_any_element()
}

fn price_row(label: &'static str, values: [String; 3]) -> Div {
    let values = values.map(|value| div().flex_1().text_right().child(value));
    div()
        .flex()
        .items_center()
        .min_h(px(37.0))
        .px(px(16.0))
        .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(label))
        .children(values)
}
