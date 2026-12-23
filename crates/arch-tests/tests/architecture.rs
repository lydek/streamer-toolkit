//! Architecture rules (docs/architecture.md §4 and §7), checked on every test run and in CI.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

use cargo_metadata::{DependencyKind, MetadataCommand};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Workspace crate name -> its normal (non-dev, non-build) workspace dependencies, plus its manifest folder.
fn workspace_graph() -> HashMap<String, (BTreeSet<String>, PathBuf)> {
    let metadata = MetadataCommand::new()
        .manifest_path(workspace_root().join("Cargo.toml"))
        .no_deps()
        .exec()
        .expect("cargo metadata");
    let members: BTreeSet<String> = metadata
        .workspace_packages()
        .iter()
        .map(|p| p.name.to_string())
        .collect();
    metadata
        .workspace_packages()
        .into_iter()
        .map(|p| {
            let deps = p
                .dependencies
                .iter()
                .filter(|d| d.kind == DependencyKind::Normal)
                .map(|d| d.name.clone())
                .filter(|name| members.contains(name))
                .collect();
            let dir = p
                .manifest_path
                .parent()
                .unwrap()
                .as_std_path()
                .to_path_buf();
            (p.name.to_string(), (deps, dir))
        })
        .collect()
}

fn is_module(dir: &Path) -> bool {
    dir.parent().is_some_and(|p| p.ends_with("modules"))
}

#[test]
fn crate_dependencies_point_inward() {
    let graph = workspace_graph();
    let modules: BTreeSet<&String> = graph
        .iter()
        .filter(|(_, (_, dir))| is_module(dir))
        .map(|(name, _)| name)
        .collect();
    assert!(
        !modules.is_empty(),
        "modules were not found under crates/modules"
    );
    let mut problems = Vec::new();
    for (name, (deps, dir)) in &graph {
        let forbidden: Vec<&String> = if is_module(dir) {
            // A module may use the core and other modules' public interfaces (Cargo rules out cycles),
            // never the adapters or the composition root.
            deps.iter()
                .filter(|d| d.as_str() != "toolkit-core" && !modules.contains(d))
                .collect()
        } else if name == "toolkit-core" {
            deps.iter().collect()
        } else if name == "integrations" {
            deps.iter()
                .filter(|d| d.as_str() != "toolkit-core")
                .collect()
        } else {
            Vec::new()
        };
        for dep in forbidden {
            problems.push(format!("{name} must not depend on {dep}"));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Every `.rs` file under `crates/` inside a folder named `layer`.
fn layer_files(layer: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![workspace_root().join("crates")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "target") {
                    continue;
                }
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && path.components().any(|c| c.as_os_str() == layer)
            {
                files.push(path);
            }
        }
    }
    files
}

/// `domain/` stays free of storage and web frameworks, including derives and full paths.
#[test]
fn domain_folders_do_not_mention_sqlx_or_axum() {
    let mut problems = Vec::new();
    for path in layer_files("domain") {
        let text = fs::read_to_string(&path).unwrap();
        for word in ["sqlx", "axum"] {
            if text.contains(word) {
                problems.push(format!("{} mentions {word}", path.display()));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The lines of `text` numbered from 0, without the items marked `#[cfg(test)]`. Relies on rustfmt's layout (CI
/// checks it): an item ends with its first line, with the next closing line at the attribute's indentation, or, when no
/// bracket was left open, with the first `;` (a value on a line of its own).
fn without_test_items(text: &str) -> Vec<(usize, &str)> {
    let mut kept = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((n, line)) = lines.next() {
        if line.trim() != "#[cfg(test)]" {
            kept.push((n, line));
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let ends = |l: &str| l.trim_end().ends_with([';', ',', '}']);
        let first = lines.by_ref().map(|(_, l)| l).find(|l| {
            let l = l.trim_start();
            !l.starts_with("#[") && !l.starts_with("//")
        });
        let opens = |l: &str| l.trim_end().ends_with(['(', '[', '{']);
        if let Some(first) = first.filter(|l| !ends(l)) {
            let mut open = opens(first);
            lines.by_ref().find(|(_, l)| {
                let body = l.trim_start();
                if !open && body.trim_end().ends_with(';') {
                    return true;
                }
                open |= opens(l);
                l.len() - body.len() == indent && body.starts_with(['}', ')', ']']) && ends(body)
            });
        }
    }
    kept
}

#[test]
fn only_the_item_marked_for_tests_is_left_out() {
    let text = "#[cfg(test)]
mod tests;
use a;
#[cfg(test)]
#[allow(dead_code)]
const X: [u8; 1] = [
    1,
];
use b;
#[cfg(test)]
const Y: u8 =
    1 + 1;
use c;
impl C {
    #[cfg(test)]
    fn d(
        e: u8,
    ) {
        f();
    }
    fn g() {}
}
";
    let kept: Vec<&str> = without_test_items(text).iter().map(|(_, l)| *l).collect();
    assert_eq!(
        kept,
        [
            "use a;",
            "use b;",
            "use c;",
            "impl C {",
            "    fn g() {}",
            "}"
        ]
    );
}

/// `application/` never uses `infrastructure` (docs/architecture.md §2); adapters are handed in, e.g. as a publish
/// callback. Comments and test items are left out.
#[test]
fn application_folders_do_not_use_infrastructure() {
    let mut problems = Vec::new();
    for path in layer_files("application") {
        let text = fs::read_to_string(&path).unwrap();
        for (n, line) in without_test_items(&text) {
            if !line.trim_start().starts_with("//") && line.contains("infrastructure") {
                problems.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// External platform SDKs live only in `integrations`; modules and `core` get internal events instead.
#[test]
fn external_sdks_stay_in_integrations() {
    const SDKS: [&str; 2] = ["obws", "tokio-tungstenite"];
    let metadata = MetadataCommand::new()
        .manifest_path(workspace_root().join("Cargo.toml"))
        .no_deps()
        .exec()
        .expect("cargo metadata");
    let problems: Vec<String> = metadata
        .workspace_packages()
        .into_iter()
        .filter(|p| p.name.as_str() != "integrations")
        .flat_map(|p| {
            p.dependencies
                .iter()
                .filter(|d| d.kind == DependencyKind::Normal && SDKS.contains(&d.name.as_str()))
                .map(move |d| format!("{} must not depend on {}", p.name, d.name))
        })
        .collect();
    assert!(problems.is_empty(), "{problems:#?}");
}
