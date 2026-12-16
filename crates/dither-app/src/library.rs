//! The palette library: built-in palettes plus user palettes stored as JSON files in
//! the app's data folder (e.g. `~/.local/share/dither-forge/palettes` on Linux,
//! `%APPDATA%\dither-forge\data\palettes` on Windows).

use dither_core::Palette;
use std::path::{Path, PathBuf};

pub struct Library {
    pub palettes: Vec<Palette>,
    dir: Option<PathBuf>,
}

impl Library {
    pub fn load() -> Self {
        let dir = directories::ProjectDirs::from("", "", "dither-forge")
            .map(|d| d.data_dir().join("palettes"));
        let mut palettes = Palette::builtins();
        if let Some(dir) = &dir {
            if let Ok(entries) = std::fs::read_dir(dir) {
                let mut user: Vec<Palette> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    })
                    .filter_map(|p| std::fs::read_to_string(p).ok())
                    .filter_map(|s| Palette::from_json(&s).ok())
                    .collect();
                user.sort_by(|a, b| (&a.category, &a.name).cmp(&(&b.category, &b.name)));
                palettes.extend(user);
            }
        }
        Self { palettes, dir }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Distinct categories, in library order.
    pub fn categories(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in &self.palettes {
            let c = p.category.clone().unwrap_or_else(|| "Other".into());
            if !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    /// Add a palette and save it into the library folder (replacing one with the same
    /// category and name).
    pub fn add(&mut self, palette: Palette) -> Result<(), String> {
        let dir = self
            .dir
            .as_ref()
            .ok_or("no data folder available on this system")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let file = format!(
            "{}{}.json",
            palette
                .category
                .as_deref()
                .map(|c| format!("{}__", sanitize(c)))
                .unwrap_or_default(),
            sanitize(&palette.name)
        );
        std::fs::write(dir.join(file), palette.to_json()).map_err(|e| e.to_string())?;
        self.palettes
            .retain(|p| !(p.name == palette.name && p.category == palette.category));
        self.palettes.push(palette);
        Ok(())
    }
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
