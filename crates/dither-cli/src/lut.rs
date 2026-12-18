//! `export-lut`: the palette mapping (nearest colour, then colour mapping) as a `.cube`.

use crate::args::Args;
use crate::process::{build_settings, ALIASES, VALUED};
use crate::{usage, Failure, Res};
use dither_core::Lut;
use std::path::Path;

pub fn run(raw: &[String]) -> Res<()> {
    let mut valued = VALUED.to_vec();
    valued.push("size");
    let args = Args::parse(raw, &valued, &["quiet"], ALIASES)?;
    let Some(out) = args.value("output") else {
        return usage("export-lut needs --output FILE.cube");
    };
    let size = match args.value("size") {
        Some(s) => s
            .parse::<usize>()
            .ok()
            .filter(|n| Lut::SIZE_RANGE.contains(n))
            .ok_or_else(|| Failure::Usage(format!("--size must be 2..=129, got «{s}»")))?,
        None => 33,
    };
    let (_, s) = build_settings(&args)?;
    let lut = Lut::from_mapping(size, &s.palette, s.metric, &s.remap);
    std::fs::write(Path::new(out), lut.to_cube())
        .map_err(|e| Failure::Run(format!("{out}: {e}")))?;
    if !args.flag("quiet") {
        println!("ok {} ({size}³) -> {out}", s.palette.name);
    }
    Ok(())
}
