use dropmill_i18n::tr;
use gpui_kit::Entity;
use gpui_kit::component::{
    input::InputState,
    select::{SearchableVec, SelectState},
    slider::SliderState,
};
use std::{collections::HashMap, path::PathBuf};

pub type SelectEntity = Entity<SelectState<SearchableVec<String>>>;
pub type CachedSelect = (Vec<(String, String)>, SelectEntity);

#[derive(Clone, Debug)]
pub enum FieldError {
    Key(&'static str),
    Message(String),
}

impl FieldError {
    pub fn display(&self) -> String {
        match self {
            Self::Key(key) => tr(key),
            Self::Message(msg) => msg.clone(),
        }
    }
}

#[derive(Default)]
pub struct InspectorState {
    pub inputs: HashMap<&'static str, Entity<InputState>>,
    pub placeholders: HashMap<&'static str, String>,
    pub selects: HashMap<&'static str, CachedSelect>,
    pub sliders: HashMap<&'static str, Entity<SliderState>>,
    pub slider_targets: HashMap<&'static str, f32>,
    pub dragging_slider: Option<&'static str>,
    pub slider_preview: HashMap<&'static str, u32>,
    pub pending: HashMap<&'static str, u64>,
    pub revision: u64,
    pub errors: HashMap<&'static str, FieldError>,
    pub advanced: bool,
    pub collapsed: bool,
    pub drawer: bool,
    pub directory: Option<PathBuf>,
    pub beside: String,
    pub common: String,
    pub preserve: bool,
    pub custom: bool,
    pub adjusted: bool,
}

impl InspectorState {
    pub fn initial() -> Self {
        Self {
            beside: "_processed".into(),
            ..Self::default()
        }
    }

    pub fn valid(&self) -> bool {
        self.pending.is_empty()
            && self.errors.is_empty()
            && (!self.custom || self.directory.is_some())
    }

    pub fn refresh_language(&mut self) {
        self.selects.clear();
    }

    pub fn clear_field_state(&mut self, key: &str) {
        self.pending.remove(key);
        self.errors.remove(key);
        self.slider_preview.remove(key);
    }

    pub fn reset_widget(&mut self, key: &str) {
        self.inputs.remove(key);
        self.clear_field_state(key);
    }
}
