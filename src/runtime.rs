//! Bridges GPUI's executor and the Tokio runtime that OpenDAL requires.
//!
//! OpenDAL futures run on a global multi-threaded Tokio runtime; GPUI tasks
//! simply `.await` the returned future (a Tokio `JoinHandle` is executor-agnostic).

use std::future::Future;

use anyhow::{Result, anyhow};
use gpui::{App, Global};

pub struct TokioRt(tokio::runtime::Runtime);

impl Global for TokioRt {}

pub fn init(cx: &mut App) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .thread_name("storage-io")
        .enable_all()
        .build()
        .expect("failed to start tokio runtime");
    cx.set_global(TokioRt(rt));
}

/// Run `fut` on the Tokio runtime; await the result from any GPUI task.
pub fn spawn_io<T, F>(cx: &App, fut: F) -> impl Future<Output = Result<T>> + use<T, F>
where
    T: Send + 'static,
    F: Future<Output = Result<T>> + Send + 'static,
{
    let handle = cx.global::<TokioRt>().0.spawn(fut);
    async move {
        handle
            .await
            .map_err(|e| anyhow!("background task failed: {e}"))?
    }
}
