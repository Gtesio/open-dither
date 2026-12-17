//! A small argument parser: `--name value`, `--name=value`, short aliases, repeatable options.

use crate::{usage, Res};

/// Parsed command line of one subcommand.
#[derive(Default)]
pub struct Args {
    pub positional: Vec<String>,
    options: Vec<(String, String)>,
    flags: Vec<String>,
}

impl Args {
    /// `valued` and `boolean` list the long names the command accepts; `aliases` maps
    /// short options to long names.
    pub fn parse(
        raw: &[String],
        valued: &[&str],
        boolean: &[&str],
        aliases: &[(&str, &str)],
    ) -> Res<Args> {
        let mut out = Args::default();
        let mut it = raw.iter();
        let mut only_positional = false;
        while let Some(arg) = it.next() {
            if only_positional || !arg.starts_with('-') || arg == "-" {
                out.positional.push(arg.clone());
                continue;
            }
            if arg == "--" {
                only_positional = true;
                continue;
            }
            let (name, inline) = match arg.split_once('=') {
                Some((n, v)) if arg.starts_with("--") => (n, Some(v.to_string())),
                _ => (arg.as_str(), None),
            };
            let long = match aliases.iter().find(|(s, _)| *s == name) {
                Some((_, l)) => l.to_string(),
                None => name.trim_start_matches('-').to_string(),
            };
            if boolean.contains(&long.as_str()) {
                if inline.is_some() {
                    return usage(format!("option --{long} takes no value"));
                }
                out.flags.push(long);
            } else if valued.contains(&long.as_str()) {
                let value = match inline {
                    Some(v) => v,
                    None => it
                        .next()
                        .cloned()
                        .ok_or_else(|| crate::Failure::Usage(format!("--{long} needs a value")))?,
                };
                out.options.push((long, value));
            } else {
                return usage(format!("unknown option «{arg}»"));
            }
        }
        Ok(out)
    }

    pub fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }

    /// The last value given for `name`.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.options
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every value given for a repeatable option, in order.
    pub fn values(&self, name: &str) -> Vec<&str> {
        self.options
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(a: &[&str]) -> Res<Args> {
        let raw: Vec<String> = a.iter().map(|s| s.to_string()).collect();
        Args::parse(&raw, &["output", "set"], &["json"], &[("-o", "output")])
    }

    #[test]
    fn parses_forms() {
        let a = parse(&[
            "in.png",
            "-o",
            "out",
            "--set=/a=1",
            "--set",
            "/b=2",
            "--json",
        ])
        .unwrap_or_else(|_| panic!());
        assert_eq!(a.positional, ["in.png"]);
        assert_eq!(a.value("output"), Some("out"));
        assert_eq!(a.values("set"), ["/a=1", "/b=2"]);
        assert!(a.flag("json"));
    }

    #[test]
    fn rejects_unknown_and_missing_values() {
        assert!(parse(&["--nope"]).is_err());
        assert!(parse(&["--output"]).is_err());
        assert!(parse(&["--json=1"]).is_err());
    }
}
