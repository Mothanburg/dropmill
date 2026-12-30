use dropmill_i18n::{Language, tr};
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl<'de> Deserialize<'de> for Appearance {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Str(String),
            Num(u8),
        }
        match Raw::deserialize(deserializer)? {
            Raw::Num(1) => Ok(Self::Light),
            Raw::Num(2) => Ok(Self::Dark),
            Raw::Num(_) => Ok(Self::System),
            Raw::Str(s) => match s.to_ascii_lowercase().as_str() {
                "light" => Ok(Self::Light),
                "dark" => Ok(Self::Dark),
                _ => Ok(Self::System),
            },
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Preferences {
    pub directory: Option<PathBuf>,
    pub language: Language,
    pub appearance: Appearance,
}

impl Preferences {
    fn file() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("DropMill/settings.json"))
    }

    pub fn load() -> Self {
        Self::file()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::file().ok_or_else(|| anyhow::anyhow!("{}", tr("errors.no_config_dir")))?;
        let parent = path.parent().unwrap();
        std::fs::create_dir_all(parent)?;
        let data = serde_json::to_vec_pretty(self)?;
        let tmp = parent.join(".settings.json.tmp");
        std::fs::write(&tmp, &data)?;
        if std::fs::rename(&tmp, &path).is_err() {
            std::fs::write(&path, &data)?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }
}
