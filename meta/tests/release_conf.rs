// Copyright 2026 Roberto Leinardi.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

//! `build-aux/release.conf`, which make, the shared scripts and the shared workflows read, names this
//! application: it agrees with the manifests, the packages and the workflows, and the scripts fetched
//! from make-common accept the real files a release runs them on. What else the scripts do, make-common's
//! own tests check.

use std::path::Path;

use meta::{document, edited, repo};
use repo_meta::flatpak::newest_release;
use repo_meta::report;
use repo_meta::scratch::ScratchRepo;
use repo_meta::toolchain::make_value;
use repo_meta::yaml::Value;
use toml::Table;

const CONF: &str = "build-aux/release.conf";
const STABLE: &str = "build-aux/com.leinardi.gx52.json";
const METAINFO: &str = "data/com.leinardi.gx52.metainfo.xml.in.in";
const DEVEL: &str = "build-aux/com.leinardi.gx52.Devel.json";

/// The files the scripts read, and the scripts.
const FILES: [&str; 10] = [
    CONF,
    STABLE,
    "Cargo.toml",
    "Cargo.lock",
    "meson.build",
    METAINFO,
    "scripts/release-conf.sh",
    "scripts/release-policy.sh",
    "scripts/app-release-bump.sh",
    "scripts/flathub-manifest.sh",
];
const REFS: &str = "scripts/flathub-refs.jq";

/// What `conf` says that the repository does not.
fn conf_problems(conf: &str) -> Vec<String> {
    let cargo: Table = repo()
        .read("Cargo.toml")
        .parse()
        .unwrap_or_else(|error| panic!("parse Cargo.toml: {error}"));
    let package = |key: &str| {
        let own = cargo.get("package").and_then(|package| package.get(key));
        let shared = cargo
            .get("workspace")
            .and_then(|workspace| workspace.get("package")?.get(key));
        own.and_then(toml::Value::as_str)
            .or_else(|| shared.and_then(toml::Value::as_str))
            .unwrap_or_default()
            .to_owned()
    };
    let key = |name: &str| make_value(conf, name).unwrap_or_default();
    let (app, module) = (key("APP_ID"), key("MODULE"));
    let id = |file: &str| {
        let manifest = document(file);
        let id = manifest.get("id").or_else(|| manifest.get("app-id"));
        id.and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    let modules: Vec<Value> = document(STABLE)
        .get("modules")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let named = modules
        .iter()
        .filter(|entry| entry.get("name").and_then(Value::as_str) == Some(module.as_str()))
        .count();
    let metainfo = format!("data/{app}.metainfo.xml.in.in");
    let mut agree = vec![
        ("APP_ID", app == id(STABLE)),
        ("APP_ID, with .Devel,", format!("{app}.Devel") == id(DEVEL)),
        // The metainfo's own <id> is a placeholder, which Meson fills from this.
        (
            "APP_ID",
            repo()
                .read("meson.build")
                .contains(&format!("\nbase_id = '{app}'\n")),
        ),
        ("APP_ID", repo().path(&metainfo).is_file()),
        ("MODULE", module == package("name")),
        ("MODULE", named == 1),
        (
            "REPOSITORY",
            format!("https://github.com/{}", key("REPOSITORY")) == package("repository"),
        ),
    ];
    // The version files of the workflows: the bump writes the metainfo of APP_ID.
    for files in version_files() {
        agree.push((
            "APP_ID, in the workflows,",
            files
                .iter()
                .any(|file| file.ends_with(".metainfo.xml.in.in"))
                && files
                    .iter()
                    .all(|file| !file.ends_with(".metainfo.xml.in.in") || *file == metainfo),
        ));
    }
    agree
        .into_iter()
        .filter(|(_, agrees)| !agrees)
        .map(|(name, _)| format!("{CONF}: {name} is not this repository's"))
        .collect()
}

/// The version files as the release workflows name them: the files the bump may change, those its merge
/// may, and those whose push starts the publish run.
fn version_files() -> [Vec<String>; 3] {
    let release = document(".github/workflows/release.yaml");
    let publish = document(".github/workflows/release-publish.yaml");
    let allowed = |workflow: &Value, job: &str| {
        workflow
            .pointer(&format!("/jobs/{job}/with/allowed_files"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    };
    let paths = publish
        .pointer("/on/push/paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    [
        allowed(&release, "bump"),
        allowed(&publish, "decide"),
        paths,
    ]
}

#[test]
fn the_release_configuration_names_this_application() {
    let conf = repo().read(CONF);
    assert_eq!(conf_problems(&conf), Vec::<String>::new());
    for (from, to) in [
        ("APP_ID=com.leinardi.gx52", "APP_ID=com.leinardi.other"),
        ("MODULE=gx52", "MODULE=x52"),
        ("REPOSITORY=leinardi/gx52", "REPOSITORY=leinardi/x52"),
    ] {
        assert!(!conf_problems(&edited(&conf, from, to)).is_empty(), "{to}");
    }
    // Another APP_ID is refused for each of the three lists of the workflows too.
    let other = conf_problems(&edited(&conf, "com.leinardi.gx52", "com.leinardi.other"));
    let workflows = other
        .iter()
        .filter(|problem| problem.contains("in the workflows"));
    assert_eq!(workflows.count(), 3, "{other:#?}");
}

/// A repository with the files a release reads, the real ones, at its last release. cargo-sources.json
/// is generated, so it is a sample, and so is cargo, which would need every source file of the
/// workspace: it does what the resolve does, moving the root package's version in Cargo.lock.
fn release_repository() -> ScratchRepo {
    let scratch = ScratchRepo::new();
    for file in FILES.into_iter().chain([REFS]) {
        scratch.write(file, &repo().read(file));
    }
    scratch.write(
        "build-aux/cargo-sources.json",
        "[{\"type\": \"file\", \"url\": \"https://example.org/x.crate\"}]\n",
    );
    scratch.write(
        "cargo",
        "#!/bin/sh\nversion=$(sed -n 's/^version = //p' Cargo.toml | head -n1)\n\
         sed -i \"/^name = .gx52.$/{n;s/.*/version = $version/}\" Cargo.lock\n",
    );
    let (succeeded, printed) = scratch.run(Path::new("chmod"), &["+x", "cargo"]);
    assert!(succeeded, "chmod: {printed}");
    scratch.git(&["add", "-A"]);
    scratch.git(&["commit", "-q", "-m", "chore(test): the release files"]);
    scratch
}

/// The next patch release after `version`. Never made by adding a digit: 1.2.0 would give 1.2.00, which
/// the scripts refuse, and this test would then fail on the merge of every X.Y.0 release.
fn next_patch(version: &str) -> String {
    let (line, patch) = version
        .rsplit_once('.')
        .unwrap_or_else(|| panic!("{version} is not X.Y.Z"));
    let patch: u32 = patch
        .parse()
        .unwrap_or_else(|error| panic!("the patch of {version}: {error}"));
    format!("{line}.{}", patch + 1)
}

#[test]
fn the_next_patch_is_a_strict_version() {
    for (version, want) in [("1.1.2", "1.1.3"), ("1.2.0", "1.2.1"), ("1.2.9", "1.2.10")] {
        assert_eq!(next_patch(version), want);
    }
}

/// [`release_repository`] with the version of the real files set to `version`.
fn released(version: &str) -> ScratchRepo {
    let current = newest_release(&repo().read(METAINFO)).expect("the metainfo has a release");
    let scratch = release_repository();
    for (file, quoted) in [
        ("Cargo.toml", format!("\nversion = \"{current}\"")),
        (
            "Cargo.lock",
            format!("name = \"gx52\"\nversion = \"{current}\""),
        ),
        ("meson.build", format!("version: '{current}'")),
        (METAINFO, format!("<release version=\"{current}\"")),
    ] {
        let content = scratch.read(file);
        assert!(content.contains(&quoted), "{file} lacks {quoted:?}");
        let other = quoted.replace(&current, version);
        scratch.write(file, &content.replacen(&quoted, &other, 1));
    }
    scratch.git(&["add", "-A"]);
    scratch.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "chore(test): the version",
    ]);
    scratch.git(&["tag", &format!("v{version}")]);
    scratch
}

/// Runs a script of `scratch` there: whether it succeeded, and what it printed.
fn run(scratch: &ScratchRepo, script: &str, args: &[&str]) -> (bool, String) {
    let script = format!("scripts/{script}");
    let args = [&["CARGO=./cargo", "bash", script.as_str()], args].concat();
    scratch.run(Path::new("env"), &args)
}

/// The shared scripts take the real files: the configuration, the version policy after 1.0.0, the bump
/// of the four version files, and the payload of the stable manifest. At the version the files carry, and
/// at one ending in .0.
#[test]
fn the_shared_scripts_accept_the_real_files() {
    let current = newest_release(&repo().read(METAINFO)).expect("the metainfo has a release");
    for version in [current.as_str(), "7.8.0"] {
        accept_the_real_files(&released(version), &next_patch(version));
    }
}

fn accept_the_real_files(scratch: &ScratchRepo, next: &str) {
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let tag = format!("v{next}");
    for (script, args) in [
        ("release-conf.sh", &[][..]),
        ("release-policy.sh", &[]),
        ("app-release-bump.sh", &[next]),
        (
            "flathub-manifest.sh",
            &[STABLE, tag.as_str(), commit, "payload"],
        ),
    ] {
        let (succeeded, printed) = run(scratch, script, args);
        assert!(succeeded, "{script}: {printed}");
    }
    let problems = [
        ("Cargo.toml", format!("version = \"{next}\"")),
        (
            "Cargo.lock",
            format!("name = \"gx52\"\nversion = \"{next}\""),
        ),
        ("meson.build", format!("version: '{next}'")),
        (METAINFO, format!("<release version=\"{next}\"")),
        (
            "payload/com.leinardi.gx52.json",
            "\"url\": \"https://github.com/leinardi/gx52.git\"".to_owned(),
        ),
        ("payload/cargo-sources.json", "x.crate".to_owned()),
    ]
    .into_iter()
    .filter(|(file, want)| !scratch.read(file).contains(want))
    .map(|(file, want)| repo_meta::Problem::at(file, format!("lacks {want}")))
    .collect::<Vec<_>>();
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control: the scripts refuse a configuration with a key they do not know, and the
/// payload one that names another module.
#[test]
fn a_wrong_configuration_is_refused() {
    let conf = repo().read(CONF);
    let commit = "0123456789abcdef0123456789abcdef01234567";
    for (wrong, script, args, want) in [
        (
            format!("{conf}APP=x\n"),
            "release-conf.sh",
            &[][..],
            "unknown key APP",
        ),
        (
            edited(&conf, "MODULE=gx52", "MODULE=x52"),
            "flathub-manifest.sh",
            &[STABLE, "v9.9.9", commit, "payload"],
            "x52 modules, expected 1",
        ),
    ] {
        let scratch = release_repository();
        scratch.write(CONF, &wrong);
        let (succeeded, printed) = run(&scratch, script, args);
        assert!(!succeeded && printed.contains(want), "{script}: {printed}");
    }
}
