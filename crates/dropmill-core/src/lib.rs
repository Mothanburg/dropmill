mod input;
mod output;
mod task;
pub use input::*;
pub use output::*;
pub use task::*;

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Category {
    Image,
    Video,
    Text,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ExecutionModel {
    Map,
    Reduce,
}
/// Product copy is kept beside each definition and selected at presentation time.
#[derive(Clone, Copy, Debug)]
pub struct Label(pub &'static str, pub &'static str);
impl Label {
    pub fn get(self, zh: bool) -> &'static str {
        if zh { self.0 } else { self.1 }
    }
}
