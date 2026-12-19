//! Between GPUI and the backend, which is a tokio library. Nothing else in the window knows tokio.

use std::{future::Future, sync::Arc};

use codez_backend::{Backend, domain::Event};
use gpui_kit::{App, Task};
use tokio::{runtime::Handle, sync::mpsc::UnboundedReceiver};

#[derive(Clone)]
pub struct Bridge {
    backend: Arc<Backend>,
    tokio: Handle,
}

impl Bridge {
    pub fn new(backend: Backend, tokio: Handle) -> Self {
        Self { backend: Arc::new(backend), tokio }
    }

    /// For calls that only read or write a small file.
    pub fn backend(&self) -> &Backend {
        &self.backend
    }

    /// Runs `work` away from the UI thread. Tasks started in it run on tokio.
    pub fn run<T: Send + 'static>(
        &self,
        cx: &App,
        work: impl FnOnce(&Backend) -> T + Send + 'static,
    ) -> Task<T> {
        let bridge = self.clone();
        cx.background_executor().spawn(async move {
            let _tokio = bridge.tokio.enter();
            work(&bridge.backend)
        })
    }
}

impl Bridge {
    /// Runs async `work` on tokio, such as a download.
    pub fn run_async<T, F>(&self, cx: &App, work: impl FnOnce(Arc<Backend>) -> F) -> Task<Option<T>>
    where
        T: Send + 'static,
        F: Future<Output = T> + Send + 'static,
    {
        let running = self.tokio.spawn(work(self.backend.clone()));
        // `None` if the work panicked.
        cx.background_executor().spawn(async move { running.await.ok() })
    }
}

/// Waits for events, then returns everything that has arrived, so that fast streaming costs one
/// redraw and not one per word. `None` when the task is over.
pub async fn next_events(events: &mut UnboundedReceiver<Event>) -> Option<Vec<Event>> {
    let mut batch = vec![events.recv().await?];
    while let Ok(event) = events.try_recv() {
        batch.push(event);
    }
    Some(batch)
}
