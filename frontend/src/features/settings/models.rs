//! Models and prices: the default model, and what the cost estimates are made of.

use gpui_kit::{Context, Div, FontWeight, component::select::Select, div, prelude::*, px, relative};

use super::{
    SettingsView, detail,
    state::{DEFAULT_MODEL, Field, PRICES},
};
use crate::{
    models::{MODELS, Model, price},
    theme::TextStyles,
    ui,
};

impl SettingsView {
    pub(super) fn models(&self, cx: &Context<Self>) -> Div {
        let per_session = detail("For new sessions. Each session remembers its own model.", cx);
        let model = div().flex_none().w(px(170.0)).child(Select::new(&self.model).h(px(32.0)).text_ui());
        let rows = vec![
            self.row(DEFAULT_MODEL, Some(per_session), model).into_any_element(),
            self.field_row(Field::Endpoint, cx),
        ];
        let about_prices = "Dollars per million tokens. Used only for the cost estimates you see. \
                            Long contexts can cost more.";
        let prices = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .pt(px(16.0))
            .text_body()
            .child(div().font_weight(FontWeight::MEDIUM).child(PRICES.title))
            .child(detail(about_prices, cx));
        div().child(ui::group(rows, cx)).child(self.highlight(PRICES, prices)).child(price_table(cx))
    }
}

fn price_table(cx: &Context<SettingsView>) -> Div {
    let head = price_row("Model", ["Input", "Output", "Cached input"].map(Into::into));
    ui::table(head, MODELS.iter().map(model_prices), cx)
}

fn model_prices(model: &Model) -> Vec<Div> {
    let prices = match price(model.name) {
        Some(price) => [price.input, price.output, price.cached].map(|dollars| format!("{dollars:.2}")),
        None => ["–"; 3].map(Into::into),
    };
    price_row(model.label, prices)
}

fn price_row(label: &'static str, values: [String; 3]) -> Vec<Div> {
    let values = values.map(|value| div().flex_1().text_right().child(value));
    [div().w(relative(0.34)).child(label)].into_iter().chain(values).collect()
}
