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
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ExecutionModel {
    Map,
    Reduce,
}
#[derive(Clone, Copy, Debug)]
pub struct ToolDescriptor {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub category: Category,
    pub model: ExecutionModel,
    pub extensions: &'static [&'static str],
    pub capabilities: &'static [&'static str],
}
