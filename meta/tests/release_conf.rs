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

use meta::{edited, repo};
use repo_meta::report;
use repo_meta::scratch::ScratchRepo;
use repo_meta::toolchain::make_value;
use repo_meta::yaml::{self, Value};
use toml::Table;

const CONF: &str = "build-aux/release.conf";
const STABLE: &str = "build-aux/com.leinardi.gx52.json";
const DEVEL: &str = "build-aux/com.leinardi.gx52.Devel.json";

/// The files the scripts read, and the scripts.
const FILES: [&str; 10] = [
    CONF,
    STABLE,
    "Cargo.toml",
    "Cargo.lock",
    "meson.build",
    "data/com.leinardi.gx52.metainfo.xml.in.in",
    "scripts/release-conf.sh",
    "scripts/release-policy.sh",
    "scripts/app-release-bump.sh",
    "scripts/flathub-manifest.sh",
];
const REFS: &str = "scripts/flathub-refs.jq";

fn manifest(file: &str) -> Value {
    yaml::parse(file, &repo().read(file)).unwrap_or_else(|problem| panic!("{problem}"))
}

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
        let manifest = manifest(file);
        let id = manifest.get("id").or_else(|| manifest.get("app-id"));
        id.and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    let modules: Vec<Value> = manifest(STABLE)
        .get("modules")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let named = modules
        .iter()
        .filter(|entry| entry.get("name").and_then(Value::as_str) == Some(module.as_str()))
        .count();
    [
        ("APP_ID", app == id(STABLE)),
        ("APP_ID, with .Devel,", format!("{app}.Devel") == id(DEVEL)),
        (
            "APP_ID",
            repo()
                .path(&format!("data/{app}.metainfo.xml.in.in"))
                .is_file(),
        ),
        ("MODULE", module == package("name")),
        ("MODULE", named == 1),
        (
            "REPOSITORY",
            format!("https://github.com/{}", key("REPOSITORY")) == package("repository"),
        ),
    ]
    .into_iter()
    .filter(|(_, agrees)| !agrees)
    .map(|(name, _)| format!("{CONF}: {name} is not this repository's"))
    .collect()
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

fn version() -> String {
    make_value(&repo().read("Cargo.toml"), "version")
        .map(|version| version.trim_matches('"').to_owned())
        .expect("Cargo.toml has a version")
}

/// Runs a script of `scratch` there: whether it succeeded, and what it printed.
fn run(scratch: &ScratchRepo, script: &str, args: &[&str]) -> (bool, String) {
    let script = format!("scripts/{script}");
    let args = [&["CARGO=./cargo", "bash", script.as_str()], args].concat();
    scratch.run(Path::new("env"), &args)
}

/// The shared scripts take the real files: the configuration, the version policy after 1.0.0, the bump
/// of the four version files, and the payload of the stable manifest.
#[test]
fn the_shared_scripts_accept_the_real_files() {
    let scratch = release_repository();
    let version = version();
    scratch.git(&["tag", &format!("v{version}")]);
    let next = format!("{version}0");
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let tag = format!("v{next}");
    for (script, args) in [
        ("release-conf.sh", &[][..]),
        ("release-policy.sh", &[]),
        ("app-release-bump.sh", &[next.as_str()]),
        (
            "flathub-manifest.sh",
            &[STABLE, tag.as_str(), commit, "payload"],
        ),
    ] {
        let (succeeded, printed) = run(&scratch, script, args);
        assert!(succeeded, "{script}: {printed}");
    }
    let problems = [
        ("Cargo.toml", format!("version = \"{next}\"")),
        (
            "Cargo.lock",
            format!("name = \"gx52\"\nversion = \"{next}\""),
        ),
        ("meson.build", format!("version: '{next}'")),
        (
            "data/com.leinardi.gx52.metainfo.xml.in.in",
            format!("<release version=\"{next}\""),
        ),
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
