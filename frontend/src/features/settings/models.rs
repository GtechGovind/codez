//! Models and prices: the default model, and what the cost estimates are made of.

use gpui_kit::{AnyElement, Context, Div, FontWeight, component::select::Select, div, prelude::*, px};

use super::{
    SettingsView, detail,
    state::{DEFAULT_MODEL, Field, PRICES},
};
use crate::{
    models::{MODELS, Model, price},
    theme::{TextStyles, colors},
    ui,
};

impl SettingsView {
    pub(super) fn models(&self, cx: &Context<Self>) -> Div {
        let per_session = detail("For new sessions. Each session remembers its own model.", cx);
        let model = div().flex_none().w(px(170.0)).child(Select::new(&self.model).h(px(30.0)).text_ui());
        let rows = vec![
            self.row(DEFAULT_MODEL, Some(per_session), model, cx).into_any_element(),
            self.field_row(Field::Endpoint, cx),
        ];
        let about_prices = "Dollars per million tokens. Used only for the cost estimates you see. \
                            Long contexts can cost more.";
        let prices = div()
            .pt(px(8.0))
            .child(div().font_weight(FontWeight::MEDIUM).child(PRICES.title))
            .child(detail(about_prices, cx));
        div().child(ui::group(rows, cx)).child(self.highlight(PRICES, prices, cx)).child(price_table(cx))
    }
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
