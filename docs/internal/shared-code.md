# Shared code

GX52's repository tooling is shared with the author's other projects. Each piece lives in one place
and is pinned here:

| From | What | Pinned by |
| --- | --- | --- |
| [make-common](https://github.com/leinardi/make-common) | the make fragments and the release scripts named in the `Makefile` (`MK_COMMON_FILES`, `MK_COMMON_SCRIPTS`), and the `check-license-headers` hook | the committed copies and the commit in `.mk/.mk-common-version`; the hook's `rev` |
| [gh-reusable-workflows](https://github.com/leinardi/gh-reusable-workflows) | the release and warm-up workflows the ones here call | the full commit SHA of each `uses:` |
| [gh-composite-actions](https://github.com/leinardi/gh-composite-actions) | `ci-changes`, `ci-result`, `setup-cargo-deny` | the same |
| [ai-code-review](https://github.com/leinardi/ai-code-review) | the review of every pull request (`ai-review.yaml`) | the tag `v1`, which every 1.x release moves, so there is no pin to move here |
| [rust-common](https://github.com/leinardi/rust-common) | `repo-meta`, the repository checks the meta-tests run | the dependency in `meta/Cargo.toml` and `meta/Cargo.lock` |

A change to any of them is made there and released, then the pin is moved here: `make
mk-common-update` for make-common, Dependabot or an edit for the others. Never edit a fetched file
here.

## Why rust-common is used in meta/ only

The application depends on none of rust-common's crates:

- Its crates other than `repo-meta` serve services: a settings file, an HTTP server, MQTT, Docker
  images. A GTK application has none of these, and rust-common holds no GTK code.
- A dependency of the application enters `Cargo.lock`, the licence and advisory policy of
  `deny.toml`, and `cargo-sources.json`, from which Flathub builds offline. A git dependency there
  needs a source entry of its own and a review on Flathub, for code the application would not run.

`meta/` is a workspace of its own for that reason
([architecture.md](../architecture.md#workspace)): `repo-meta` and what it needs stay in
`meta/Cargo.lock`.

## What stays here

- What is GX52's in the shared tools: `build-aux/release.conf` ([release.md](release.md)), the
  parameters of each meta-test, the inputs of each workflow call.
- The jobs and triggers: `ci.yaml`, `release.yaml`, `release-publish.yaml`, `scheduled-scan.yaml`
  and `ai-review.yaml`, with the reviewer's settings in `.ai-code-review.yaml`.
- The meta-tests of rules only this repository has, next to the shared ones in `meta/tests/`. Each
  shared check is run on the real files and on altered copies of them, so a wrong parameter that
  makes it pass on nothing fails too.
