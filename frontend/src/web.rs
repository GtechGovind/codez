//! Loads pictures from the web. GPUI asks for them, but brings no client of its own.

use std::{sync::Arc, time::Duration};

use anyhow::ensure;
use futures::{FutureExt, future::BoxFuture};
use gpui_kit::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};
use tokio::runtime::Handle;

/// GPUI takes no larger picture either.
const LARGEST: usize = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);

struct WebClient {
    client: reqwest::Client,
    tokio: Handle,
}

pub fn client(tokio: Handle) -> anyhow::Result<Arc<dyn HttpClient>> {
    let client = reqwest::Client::builder().user_agent("codez").timeout(TIMEOUT).build()?;
    Ok(Arc::new(WebClient { client, tokio }))
}

impl HttpClient for WebClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    /// Only the address is used, because a picture needs no more.
    fn send(&self, request: Request<AsyncBody>) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let request = self.client.get(request.uri().to_string());
        let answer = self.tokio.spawn(async move {
            let mut answer = request.send().await?;
            let status = answer.status();
            let mut body = Vec::new();
            while let Some(part) = answer.chunk().await? {
                body.extend_from_slice(&part);
                ensure!(body.len() <= LARGEST, "the picture is too large");
            }
            Ok(Response::builder().status(status).body(body.into())?)
        });
        // GPUI drops the future when the picture is no longer needed. Dropping a tokio task does not stop
        // it, so the guard aborts it: otherwise it would download on for up to 30 s.
        let guard = AbortOnDrop(answer.abort_handle());
        async move {
            let answer = answer.await?;
            drop(guard);
            answer
        }
        .boxed()
    }
}

struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
