//! The models of the providers, and what is left to use there.

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use codez_backend::domain::{CustomProvider, ModelInfo};
use gpui_kit::Context;

use super::AppState;
use crate::models::{self, OLLAMA, Provider};

/// A list older than this is loaded again when the picker shows it.
const FRESH_S: u64 = 24 * 60 * 60;

impl AppState {
    /// After each change of the settings or of the lists of models.
    pub(super) fn update_groups(&self) {
        models::set_groups(&self.settings, &self.loaded_models, self.ollama_models.as_deref());
    }

    /// Asks a provider for its models. Until it answers, the ones from before stay.
    pub fn load_models(&mut self, provider: Provider, cx: &mut Context<Self>) {
        if provider == OLLAMA {
            return self.check_providers(cx);
        }
        if !self.loading_models.insert(provider.id) {
            return;
        }
        self.model_problems.remove(provider.id);
        let id = provider.id;
        let loaded = self.bridge.run_async(cx, move |backend| async move { backend.load_models(id).await });
        cx.spawn(async move |app, cx| {
            let loaded = loaded.await;
            let _ = app.update(cx, |app, cx| {
                app.loading_models.remove(id);
                match loaded {
                    Some(Ok(list)) => {
                        app.loaded_models.insert(id.into(), list);
                        app.update_groups();
                    }
                    Some(Err(error)) => {
                        app.model_problems.insert(id, format!("{error:#}"));
                    }
                    None => {
                        app.model_problems.insert(id, "Codez hit an internal error".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Loads the models of a provider that is set up, if they were never loaded or long ago. Not again after
    /// it failed: the user can do that.
    pub fn load_old_models(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let is_set_up = provider.is_custom() || self.is_connected(provider);
        let has_failed = self.model_problems.contains_key(provider.id);
        // With a custom address from an older version, the lists cannot be loaded.
        if provider == OLLAMA || !is_set_up || has_failed || self.settings.endpoint.is_some() {
            return;
        }
        let age = self.loaded_models.get(provider.id).map(|list| now_s().saturating_sub(list.loaded_at));
        if age.is_none_or(|age| age > FRESH_S) {
            self.load_models(provider, cx);
        }
    }

    /// The models of every provider that is set up, and what is left there.
    pub fn refresh_providers(&mut self, cx: &mut Context<Self>) {
        let groups = models::groups();
        let providers = groups.iter().map(|group| group.provider);
        for provider in providers.filter(|provider| self.is_connected(*provider)).collect::<Vec<_>>() {
            self.load_models(provider, cx);
        }
        self.load_balances(cx);
    }

    /// Asks the providers that tell it how much is left to use.
    pub fn load_balances(&mut self, cx: &mut Context<Self>) {
        for provider in models::known_providers().filter(|provider| tells_balance(*provider)) {
            if !self.is_connected(provider) {
                continue;
            }
            let id = provider.id;
            let balance = self.bridge.run_async(cx, move |backend| async move { backend.balance(id).await });
            cx.spawn(async move |app, cx| {
                // Without an answer the app shows nothing, as for the providers that never tell it.
                let balance = balance.await.and_then(Result::ok).flatten();
                let _ = app.update(cx, |app, cx| {
                    match balance {
                        Some(balance) => app.balances.insert(id, balance),
                        None => app.balances.remove(id),
                    };
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// When the oldest list of models was loaded, in seconds before now. `None` if there is none.
    pub fn models_age_s(&self) -> Option<u64> {
        let oldest = self.loaded_models.values().map(|list| list.loaded_at).min()?;
        Some(now_s().saturating_sub(oldest))
    }

    /// The models that the picker shows of a provider. All of them, also later ones, if `ids` is `None`.
    pub fn choose_models(
        &mut self,
        provider: Provider,
        ids: Option<Vec<String>>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.save_settings(
            |settings| {
                let custom = settings.custom_providers.iter_mut().find(|custom| custom.id == provider.id);
                match (custom, ids) {
                    (Some(custom), ids) => custom.models = ids.unwrap_or_default(),
                    (None, Some(ids)) => {
                        settings.chosen_models.insert(provider.id.into(), ids);
                    }
                    (None, None) => {
                        settings.chosen_models.remove(provider.id);
                    }
                }
            },
            cx,
        )
    }

    /// Adds a custom provider or changes it. `found` are the models it offers, if they were loaded.
    pub fn save_provider(
        &mut self,
        provider: CustomProvider,
        key: Option<&str>,
        found: Option<Vec<ModelInfo>>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.bridge.backend().save_provider(provider, key, found)?;
        self.read_providers(cx)
    }

    pub fn remove_provider(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        self.bridge.backend().remove_provider(id)?;
        self.model_problems.retain(|provider, _| *provider != id);
        self.read_providers(cx)
    }

    fn read_providers(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.settings = self.bridge.backend().settings()?;
        self.loaded_models = self.bridge.backend().models();
        self.update_groups();
        cx.notify();
        Ok(())
    }

    /// Asks the endpoint of a custom provider that may not be saved yet.
    pub fn find_models(
        &self,
        provider: CustomProvider,
        key: String,
        cx: &Context<Self>,
    ) -> gpui_kit::Task<Option<Result<Vec<ModelInfo>>>> {
        self.bridge.run_async(cx, move |backend| async move {
            backend.find_models(&provider, Some(key.as_str())).await
        })
    }
}

/// The providers that say what is left with a normal key.
fn tells_balance(provider: Provider) -> bool {
    matches!(provider.id, "open_router" | "deepseek")
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}
