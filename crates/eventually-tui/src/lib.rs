//! Terminal application and pure rendering functions.
mod app;
mod render;
mod terminal;
pub use app::{App, ChatMessage};
pub use render::render;
pub use terminal::run;
