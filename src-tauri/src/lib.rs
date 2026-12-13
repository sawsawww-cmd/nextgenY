pub mod domain;
pub mod downloader;
pub mod multimedia;
pub mod pipeline;
pub mod processes;
pub mod runtime;
pub mod storage;
pub mod validate;

mod app;
mod music;
mod queue;

pub fn run() {
    app::run();
}
