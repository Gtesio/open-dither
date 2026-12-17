//! End-to-end tests: run the real binary.

use dither_core::project::{Project, StillAnimation};
use dither_core::{io, Image};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dither-forge-cli"))
        .args(args)
        .output()
        .expect("binary runs")
}

fn code(o: &Output) -> i32 {
    o.status.code().expect("exit code")
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dfcli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn gradient(path: &Path) {
    let mut img = Image::new(32, 16, [0, 0, 0, 255]);
    for x in 0..32 {
        for y in 0..16 {
            img.set(x, y, [(x * 8) as u8, (x * 8) as u8, (x * 8) as u8, 255]);
        }
    }
    io::save(&img, path).unwrap();
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn processes_one_file_with_options() {
    let d = temp("one");
    gradient(&d.join("in.png"));
    let out = d.join("out.png");
    let o = cli(&[
        "process",
        s(&d.join("in.png")),
        "-a",
        "threshold",
        "--palette",
        "amber",
        "--scale",
        "2",
        "-o",
        s(&out),
    ]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let img = io::load(&out).unwrap();
    assert_eq!((img.width(), img.height()), (32, 16));
    // Only the two Amber colours appear.
    let mut colours: Vec<_> = img.pixels().to_vec();
    colours.sort();
    colours.dedup();
    assert_eq!(colours.len(), 2);
}

#[test]
fn folder_input_with_json_report_and_partial_failure() {
    let d = temp("folder");
    let src = d.join("src");
    std::fs::create_dir_all(&src).unwrap();
    gradient(&src.join("a.png"));
    gradient(&src.join("b.png"));
    std::fs::write(src.join("bad.png"), b"nope").unwrap();
    let out = d.join("out");
    let o = cli(&["process", s(&src), "-o", s(&out), "--json"]);
    assert_eq!(code(&o), 1);
    let report: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(report["ok"], false);
    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert!(out.join("a-dithered.png").is_file() && out.join("b-dithered.png").is_file());
    assert!(results.iter().any(|r| r["status"] == "error"));
}

#[test]
fn usage_errors_exit_2_and_write_nothing() {
    let d = temp("usage");
    gradient(&d.join("in.png"));
    let input = s(&d.join("in.png")).to_string();
    for args in [
        vec!["nope"],
        vec!["process"],
        vec!["process", &input, "--set", "/missing=1"],
        vec!["process", &input, "-a", "no-such-algorithm"],
        vec!["process", &input, "--bogus"],
        vec!["process", "does-not-exist.png"],
    ] {
        assert_eq!(code(&cli(&args)), 2, "{args:?}");
    }
    assert!(!d.join("in-dithered.png").exists());
}

#[test]
fn project_frames_follow_the_timeline() {
    let d = temp("project");
    gradient(&d.join("in.png"));
    let mut p = Project {
        source: Some("in.png".into()),
        still_animation: Some(StillAnimation {
            duration: 0.2,
            fps: 10.0,
        }),
        ..Default::default()
    };
    p.timeline.track_mut("/adjustments/exposure").set(0, 0.0);
    p.timeline.track_mut("/adjustments/exposure").set(1, 1.0);
    std::fs::write(d.join("p.dforge"), p.to_json()).unwrap();
    let out = d.join("frames");
    let o = cli(&[
        "process",
        "-p",
        s(&d.join("p.dforge")),
        "--frames",
        "all",
        "-o",
        s(&out),
        "-a",
        "threshold",
    ]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let dark = io::load(out.join("in-dithered-0000.png")).unwrap();
    let lit = io::load(out.join("in-dithered-0001.png")).unwrap();
    assert!(dark.pixels().iter().all(|p| p[0] == 0));
    assert!(lit.pixels().iter().any(|p| p[0] == 255));
}

#[test]
fn text_svg_and_introspection() {
    let d = temp("misc");
    gradient(&d.join("in.png"));
    let o = cli(&[
        "process",
        s(&d.join("in.png")),
        "--mode",
        "ascii",
        "-o",
        s(&d.join("a.txt")),
    ]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!std::fs::read_to_string(d.join("a.txt")).unwrap().is_empty());
    let o = cli(&[
        "process",
        s(&d.join("in.png")),
        "-f",
        "svg",
        "-o",
        s(&d.join("v.svg")),
    ]);
    assert_eq!(code(&o), 0);
    assert!(std::fs::read_to_string(d.join("v.svg"))
        .unwrap()
        .contains("<svg"));

    let o = cli(&["list", "algorithms", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v.as_array().unwrap().len() > 20);
    let o = cli(&["defaults"]);
    assert!(serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()["scale"] == 1);
    assert_eq!(code(&cli(&["help", "process"])), 0);
}
