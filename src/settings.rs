use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Side {
    #[default]
    Right,
    Left,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    pub favorite_teams: Vec<String>,
    pub side: Side,
    pub widget_visible: bool,
    /// Only the teams and the score in the Mac's menu bar, where space is short.
    pub compact: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { favorite_teams: vec![], side: Side::Right, widget_visible: true, compact: false }
    }
}

impl Settings {
    /// A missing or damaged file gives the defaults: settings must never stop the widget from starting.
    pub fn load(path: &Path) -> Settings {
        fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Write aside and swap, so a crash cannot leave half a file.
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_bad_files() {
        let folder = std::env::temp_dir().join(format!("nbawidget-test-{}", std::process::id()));
        let path = folder.join("new").join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());
        let settings = Settings { favorite_teams: vec!["LAL".into(), "GS".into()], side: Side::Left, widget_visible: false, compact: true };
        settings.save(&path).unwrap();
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
        for bad in ["", "{", "null", r#"{"FavoriteTeams":null}"#, r#"{"Side":"Up"}"#] {
            fs::write(&path, bad).unwrap();
            assert_eq!(Settings::load(&path), Settings::default(), "{bad}");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn reads_the_file_of_the_previous_version() {
        let old = "{\r\n  \"FavoriteTeams\": [\r\n    \"LAL\"\r\n  ],\r\n  \"Side\": \"Left\",\r\n  \"WidgetVisible\": true\r\n}";
        let settings: Settings = serde_json::from_str(old).unwrap();
        assert_eq!((settings.favorite_teams, settings.side), (vec!["LAL".to_string()], Side::Left));
    }
}
