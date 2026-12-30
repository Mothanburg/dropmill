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
