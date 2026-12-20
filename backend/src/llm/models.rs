//! Asks a provider which models it has, and how much is left to use there.

use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use genai::adapter::AdapterKind;
use reqwest::{Client, RequestBuilder, StatusCode, redirect::Policy};
use serde_json::Value;

use super::model::{has_effort, without_effort};
use crate::domain::{Balance, ModelInfo};

const TIMEOUT: Duration = Duration::from_secs(20);
/// OpenRouter's list of 480 models has about 1 MB.
const MAX_ANSWER_BYTES: usize = 16 * 1024 * 1024;

/// Parts of the names of models that cannot chat.
const NOT_FOR_CHAT: [&str; 14] = [
    "embed",
    "whisper",
    "tts",
    "audio",
    "realtime",
    "image",
    "imagine",
    "video",
    "transcribe",
    "moderation",
    "guard",
    "instruct",
    "live",
    "search",
];

/// Where a provider that Codez knows lists its models. `None` if Codez cannot ask it.
pub fn models_url(provider: &str) -> Option<&'static str> {
    Some(match provider {
        "anthropic" => "https://api.anthropic.com/v1/models?limit=1000",
        "openai" => "https://api.openai.com/v1/models",
        "gemini" => "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000",
        "groq" => "https://api.groq.com/openai/v1/models",
        "xai" => "https://api.x.ai/v1/models",
        "deepseek" => "https://api.deepseek.com/models",
        "open_router" => "https://openrouter.ai/api/v1/models",
        _ => return None,
    })
}

/// The models at this address, without those that an agent cannot use.
pub async fn list_models(provider: &str, url: &str, key: Option<&str>) -> Result<Vec<ModelInfo>> {
    let answer = ask(provider, url, key).await?;
    let models = read_models(provider, &answer).context("the models endpoint gave no list of models")?;
    ensure!(!models.is_empty(), "the models endpoint gave an empty list");
    Ok(models)
}

/// What is left to use. `None` if the provider does not tell it, or has no limit for this key.
pub async fn balance(provider: &str, key: &str) -> Result<Option<Balance>> {
    match provider {
        "open_router" => {
            let answer = ask(provider, "https://openrouter.ai/api/v1/key", Some(key)).await?;
            if let Some(balance) = key_limit(&answer) {
                return Ok(Some(balance));
            }
            // A key without a limit of its own uses the credits of the account, which not every key may read.
            let credits = ask(provider, "https://openrouter.ai/api/v1/credits", Some(key)).await;
            Ok(credits.ok().as_ref().and_then(account_credits))
        }
        "deepseek" => {
            let answer = ask(provider, "https://api.deepseek.com/user/balance", Some(key)).await?;
            Ok(deepseek_balance(&answer))
        }
        _ => Ok(None),
    }
}

async fn ask(provider: &str, url: &str, key: Option<&str>) -> Result<Value> {
    // Without redirects: the key must not go to another address than the one that was asked for.
    let client = Client::builder().timeout(TIMEOUT).redirect(Policy::none()).build()?;
    let request = with_key(client.get(url), provider, key);
    let mut response = request.send().await.map_err(|error| {
        let problem = if error.is_timeout() { "did not answer in time" } else { "could not be reached" };
        // Without its address, which can hold a key that the user typed into it.
        anyhow::Error::new(error.without_url()).context(format!("the provider {problem}"))
    })?;
    match response.status() {
        status if status.is_success() => {}
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => bail!("the provider refused the API key"),
        StatusCode::NOT_FOUND => bail!("there is nothing at this address (404)"),
        status => bail!("the provider answered {status}"),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(reqwest::Error::without_url)? {
        bytes.extend_from_slice(&chunk);
        ensure!(bytes.len() <= MAX_ANSWER_BYTES, "the provider's answer is too large");
    }
    serde_json::from_slice(&bytes).context("the provider's answer is not JSON")
}

fn with_key(request: RequestBuilder, provider: &str, key: Option<&str>) -> RequestBuilder {
    let request = match provider {
        "anthropic" => request.header("anthropic-version", "2023-06-01"),
        _ => request,
    };
    match (provider, key) {
        (_, None) => request,
        ("anthropic", Some(key)) => request.header("x-api-key", key),
        ("gemini", Some(key)) => request.header("x-goog-api-key", key),
        (_, Some(key)) => request.bearer_auth(key),
    }
}

/// Every provider answers with a list in `data` or `models`, and a few with only the list.
fn read_models(provider: &str, answer: &Value) -> Option<Vec<ModelInfo>> {
    let list = [&answer["data"], &answer["models"], answer].into_iter().find_map(Value::as_array)?;
    let mut list: Vec<&Value> = list.iter().filter(|model| is_usable(provider, model)).collect();
    // The newest first, where the provider says when a model came out. The others keep their order.
    list.sort_by_key(|model| std::cmp::Reverse(model["created"].as_u64().unwrap_or(0)));
    let mut models: Vec<ModelInfo> = Vec::new();
    for model in list {
        let Some(id) = id_of(model).filter(|id| !models.iter().any(|model| model.id == *id)) else {
            continue;
        };
        let name = ["display_name", "displayName", "name"].iter().find_map(|field| model[*field].as_str());
        let window =
            ["context_length", "context_window", "max_input_tokens", "inputTokenLimit", "max_model_len"];
        models.push(ModelInfo {
            id: id.into(),
            name: name.filter(|name| !name.trim().is_empty() && !name.ends_with(id)).map(Into::into),
            context_window: window
                .iter()
                .find_map(|field| model[*field].as_u64())
                .filter(|window| *window > 0),
            is_free: provider == "open_router" && is_free(&model["pricing"]),
            sees_pictures: sees_pictures(model),
        });
    }
    Some(models)
}

/// OpenRouter lists what a model reads: `"architecture": { "input_modalities": ["text", "image"] }`.
fn sees_pictures(model: &Value) -> Option<bool> {
    let inputs = model["architecture"]["input_modalities"].as_array()?;
    Some(inputs.iter().any(|input| input == "image"))
}

/// OpenRouter writes each price as a text, such as `"0.00000075"`. A model is free if all of them are 0.
fn is_free(pricing: &Value) -> bool {
    let is_zero = |price: &Value| price.as_str().and_then(|price| price.parse::<f64>().ok()) == Some(0.0);
    let has_both = pricing["prompt"].is_string() && pricing["completion"].is_string();
    let mut prices = pricing.as_object().into_iter().flat_map(|prices| prices.values());
    has_both && prices.all(|price| !price.is_string() || is_zero(price))
}

/// Gemini writes `models/` before its names.
fn id_of(model: &Value) -> Option<&str> {
    let id = model["id"].as_str().or(model["name"].as_str()).or(model.as_str())?;
    Some(id.strip_prefix("models/").unwrap_or(id)).filter(|id| !id.trim().is_empty())
}

/// Whether an agent can work with this model. What the user's own server offers is always shown.
fn is_usable(provider: &str, model: &Value) -> bool {
    let Some(id) = id_of(model) else { return false };
    let has = |field: &str, wanted: &str| {
        model[field].as_array().is_some_and(|list| list.iter().any(|entry| entry == wanted))
    };
    let can_chat = !NOT_FOR_CHAT.iter().any(|part| id.contains(part));
    let is_right = match provider {
        // The batch variants answer hours later.
        "open_router" => has("supported_parameters", "tools") && !id.ends_with(":batch"),
        "gemini" => can_chat && has("supportedGenerationMethods", "generateContent"),
        "openai" => {
            can_chat
                && matches!(AdapterKind::from_model(id), Ok(AdapterKind::OpenAI | AdapterKind::OpenAIResp))
        }
        "anthropic" | "groq" | "xai" | "deepseek" => can_chat,
        _ => true,
    };
    // Such as `gpt-5.1-codex-max`: the end of its name would be taken for how much it should think.
    let is_misread = has_effort(&format!("{provider}::{id}")) && without_effort(id) != id;
    is_right && !is_misread
}

fn key_limit(answer: &Value) -> Option<Balance> {
    let key = &answer["data"];
    Some(Balance {
        left: key["limit_remaining"].as_f64()?,
        total: key["limit"].as_f64(),
        currency: "USD".into(),
    })
}

fn account_credits(answer: &Value) -> Option<Balance> {
    let (total, used) = (answer["data"]["total_credits"].as_f64()?, answer["data"]["total_usage"].as_f64()?);
    Some(Balance { left: total - used, total: Some(total), currency: "USD".into() })
}

/// DeepSeek writes the amounts as texts, one for each currency.
fn deepseek_balance(answer: &Value) -> Option<Balance> {
    let balances = answer["balance_infos"].as_array()?.iter().filter_map(|balance| {
        let left = balance["total_balance"].as_str()?.parse().ok()?;
        Some(Balance { left, total: None, currency: balance["currency"].as_str()?.into() })
    });
    balances.reduce(|best, next| if best.left > 0.0 { best } else { next })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn ids(provider: &str, answer: Value) -> Vec<String> {
        read_models(provider, &answer).unwrap().into_iter().map(|model| model.id).collect()
    }

    #[test]
    fn only_models_that_an_agent_can_use_are_listed() {
        let tools = json!(["tools", "temperature"]);
        let answer = json!({ "data": [
            { "id": "qwen/qwen4-max", "supported_parameters": tools, "created": 1 },
            { "id": "a/new", "supported_parameters": tools, "created": 2 },
            { "id": "a/new:batch", "supported_parameters": tools, "created": 2 },
            { "id": "a/writer", "supported_parameters": ["temperature"] },
        ] });
        assert_eq!(ids("open_router", answer), ["a/new", "qwen/qwen4-max"], "the newest first");

        let names = ["gpt-6-sol", "gpt-5.1-codex-max", "whisper-1", "gpt-6-realtime", "text-embedding-3"];
        let answer = json!({ "data": names.map(|id| json!({ "id": id })) });
        assert_eq!(ids("openai", answer), ["gpt-6-sol"]);
        assert_eq!(
            ids("custom.a", json!([{ "id": "my-embedder" }, { "id": "b-max" }])),
            ["my-embedder", "b-max"]
        );
    }

    #[test]
    fn a_model_is_free_only_if_every_price_is_zero() {
        assert!(is_free(&json!({ "prompt": "0", "completion": "0.0" })));
        assert!(!is_free(&json!({ "prompt": "0", "completion": "0", "web_search": "0.01" })));
        assert!(!is_free(&json!({ "prompt": "-1", "completion": "-1" })), "it depends on the model chosen");
        assert!(!is_free(&Value::Null), "not known");
    }

    #[test]
    fn openrouter_says_which_models_see_pictures() {
        let reads = |inputs: Value| json!({ "architecture": { "input_modalities": inputs } });
        assert_eq!(sees_pictures(&reads(json!(["text", "image"]))), Some(true));
        assert_eq!(sees_pictures(&reads(json!(["text"]))), Some(false));
        assert_eq!(sees_pictures(&json!({ "id": "a" })), None, "not known");
    }

    #[test]
    fn each_provider_names_its_fields_in_its_own_way() {
        let gemini = json!({ "models": [{ "name": "models/gemini-4-neon", "displayName": "Gemini 4 Neon",
            "inputTokenLimit": 1000, "supportedGenerationMethods": ["generateContent"] }] });
        let neon = |window| ModelInfo {
            id: "gemini-4-neon".into(),
            name: Some("Gemini 4 Neon".into()),
            context_window: window,
            is_free: false,
            sees_pictures: None,
        };
        assert_eq!(read_models("gemini", &gemini), Some(vec![neon(Some(1000))]));
        let plain = json!({ "data": [{ "id": "gemini-4-neon", "display_name": "Gemini 4 Neon" }] });
        assert_eq!(read_models("anthropic", &plain), Some(vec![neon(None)]));
        assert_eq!(read_models("custom.a", &json!({ "error": "no" })), None);
    }

    #[test]
    fn what_is_left_is_read_as_each_provider_writes_it() {
        let limited = json!({ "data": { "limit": 20.0, "limit_remaining": 12.5, "usage": 7.5 } });
        let usd = |left, total| Some(Balance { left, total, currency: "USD".into() });
        assert_eq!(key_limit(&limited), usd(12.5, Some(20.0)));
        assert_eq!(key_limit(&json!({ "data": { "limit": null, "limit_remaining": null } })), None);
        let credits = json!({ "data": { "total_credits": 10.0, "total_usage": 4.0 } });
        assert_eq!(account_credits(&credits), usd(6.0, Some(10.0)));
        let deepseek = json!({ "balance_infos": [
            { "currency": "CNY", "total_balance": "0.00" }, { "currency": "USD", "total_balance": "8.10" }] });
        assert_eq!(deepseek_balance(&deepseek), usd(8.10, None));
    }
}
