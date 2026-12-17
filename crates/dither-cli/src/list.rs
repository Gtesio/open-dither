//! `list`, `defaults` and `show`: let a caller discover what can be set.

use crate::args::Args;
use crate::config;
use crate::{usage, Res};
use dither_core::effects::{Effect, Layer};
use dither_core::light::{Generator, LightLayer};
use dither_core::timeline::animatable;
use dither_core::{Algorithm, ColorMetric, Palette, Settings};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;

fn print(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).expect("JSON prints"));
}

fn row(name: impl Into<String>, value: &impl Serialize) -> (String, Value) {
    (
        name.into(),
        serde_json::to_value(value).expect("serialises"),
    )
}

/// `list algorithms|palettes|effects|light|metrics|params [--json]`.
pub fn run(raw: &[String]) -> Res<()> {
    let args = Args::parse(raw, &[], &["json"], &[])?;
    let Some(what) = args.positional.first() else {
        return usage("list what? One of: algorithms, palettes, effects, light, metrics, params");
    };
    let defaults = serde_json::to_value(Settings::default()).expect("serialises");
    // (name, JSON to use in settings)
    let rows: Vec<(String, Value)> = match what.as_str() {
        "algorithms" => Algorithm::all().iter().map(|a| row(a.label(), a)).collect(),
        "palettes" => Palette::builtins()
            .iter()
            .map(|p| row(p.name.clone(), p))
            .collect(),
        "effects" => Effect::all()
            .into_iter()
            .map(|e| row(e.label(), &Layer::new(e)))
            .collect(),
        "light" => Generator::all()
            .into_iter()
            .map(|g| row(g.label(), &LightLayer::new(g)))
            .collect(),
        "metrics" => ColorMetric::ALL.iter().map(|m| row(m.label(), m)).collect(),
        "params" => animatable(&Settings::default())
            .into_iter()
            .map(|p| {
                let v = defaults.pointer(&p).cloned().unwrap_or(Value::Null);
                (p, v)
            })
            .collect(),
        other => return usage(format!("cannot list «{other}»")),
    };
    if args.flag("json") {
        let items: Vec<Value> = rows
            .iter()
            .map(|(n, v)| json!({"name": n, "value": v}))
            .collect();
        print(&Value::Array(items));
    } else {
        for (name, v) in &rows {
            if what == "params" {
                println!("{name} = {v}");
            } else {
                println!("{name}");
            }
        }
    }
    Ok(())
}

/// `defaults`: the full default settings as JSON, the shape `--settings` and `--set` patch.
pub fn defaults(raw: &[String]) -> Res<()> {
    Args::parse(raw, &[], &[], &[])?;
    print(&serde_json::to_value(Settings::default()).expect("serialises"));
    Ok(())
}

/// `show FILE`: the settings a preset or project resolves to, plus its timeline and source.
pub fn show(raw: &[String]) -> Res<()> {
    let args = Args::parse(raw, &[], &[], &[])?;
    let [file] = args.positional.as_slice() else {
        return usage("show takes exactly one preset or project file");
    };
    let l = config::load(Path::new(file))?;
    print(&json!({
        "settings": l.settings,
        "timeline": l.timeline,
        "still_animation": l.still,
        "source": l.source,
        "notes": l.notes,
    }));
    Ok(())
}
