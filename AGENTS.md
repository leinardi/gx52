# AGENTS.md

## What this is

GX52 is a GNOME desktop application that configures the Logitech (Saitek) X52 and X52 Pro
HOTAS on Linux: LEDs, brightness, the MFD (multi-function display) text and clocks, and
profiles. It is distributed through Flathub as `com.leinardi.gx52`.

The application is rewritten from Python + GTK 3 to Rust + gtk4-rs + libadwaita; the trunk is
`main`. The legacy `0.7.x` Python application is no longer in the tree; its tags keep it. The
decisions behind the rewrite are recorded in
[`docs/internal/history/rewrite-analysis.md`](docs/internal/history/rewrite-analysis.md), the
preparation in [`docs/internal/history/preparation.md`](docs/internal/history/preparation.md) and
the spike results in [`docs/internal/research/spikes/`](docs/internal/research/spikes/). Tooling
that is decided but not set up yet is tracked in
[`docs/internal/tooling-todo.md`](docs/internal/tooling-todo.md).

Layout (rewrite analysis, section 1 and 5): a Cargo workspace with `x52` (protocol, device
model, key maps, MFD charset; no GTK) and `gx52` (the application), and a second one for `meta`
(repository hygiene tests), built by Meson following the GNOME Rust app layout, with Blueprint
templates, a GResource bundle, a GSettings schema and gettext from the first commit.
The root package `gx52` in `src/` is the libadwaita application, built by Meson (`meson.build`,
`data/`, `po/`, Flatpak manifests in `build-aux/`); `x52/` is the device library and `meta/` holds
the repository meta-tests (`meta/tests/`), in a workspace of its own with its own `Cargo.lock` and
`deny.toml`: the root excludes it, so nothing it depends on enters the application's lock file or
`cargo-sources.json`. A bare `cargo` command at the root therefore leaves `meta/` out; the make
targets run in both.

## Architecture

[`docs/architecture.md`](docs/architecture.md) describes how the app is built: the workspaces
(`gx52` and `x52`, `meta`), the threads (GTK main thread, device writer, evdev reader, virtual-mouse
loop, device watch, ksni tray) and the channels between them, the state model (device type, active
mode mapped to a profile per type, clocks, overrides), persistence, errors and logging, the sandbox
permissions, the test strategy and the 1.x extension points. What the device does, and the only
commands the app may send, are in [`docs/protocol.md`](docs/protocol.md).

## Common commands

Build / test / lint — Make wrappers around `cargo`, `meson`, `flatpak` and `pre-commit`:

```bash
make verify        # verify-rust and meson-test: every check a change has to pass
# Each rust-*, deny and audit target runs its command in both workspaces: as written here, and with
# --manifest-path meta/Cargo.toml.
make verify-rust   # rust-build, rust-fmt-check, rust-clippy (-D warnings), rust-test, rust-doc
make rust-build    # cargo build --workspace --all-targets --all-features --locked
make rust-test     # cargo test --workspace --locked (meta-tests: in their own workspace)
make rust-clippy   # cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
make rust-fmt      # cargo fmt --all
make rust-fmt-check  # cargo fmt --all --check
make rust-doc      # cargo doc --workspace --all-features --no-deps --locked, warnings as errors
make rust-deny     # cargo deny --workspace check (network required)
make rust-deny-offline  # the same without the advisories, offline (after fetching both locks)
make audit-deps    # cargo deny --workspace check advisories (network required)
make check         # pre-commit on all files: the authoritative local gate
make check-stage   # pre-commit on staging area only
make pre-commit-install  # install the pre-commit and commit-msg hooks
make help          # every target with its one-line description

make meson-setup   # meson setup _build -Dprofile=development (once; Meson reconfigures itself)
make meson-compile # build the Devel app (com.leinardi.gx52.Devel) with Meson
make meson-test    # meson test: cargo test -p gx52 -p x52, desktop, metainfo and schema validation
make meson-run     # meson devenv -C _build ./src/gx52: run uninstalled
make meson-install # meson install -C _build

make i18n-update   # extract the strings into po/gx52.pot and merge them into every catalog
make i18n-check    # the template matches the sources, the catalogs are well formed (in meson-test)

make flatpak-build # Devel Flatpak into _flatpak/repo via org.flatpak.Builder (runs meson test)
make flatpak-install  # the same without the tests, installed: flatpak run com.leinardi.gx52.Devel
make flatpak-bundle   # _flatpak/com.leinardi.gx52.Devel.flatpak
make screenshots   # flatpak-install, then the metainfo screenshots into data/screenshots (weston)
make locale-screenshots LOCALE=de  # every page in one language, into _locale-screenshots/de (weston)
make demo          # flatpak-install, then the demo video into _demo/gx52-demo.mp4 (weston, ffmpeg)
make flatpak-lint-manifest  # flatpak-builder-lint on both manifests (also a pre-commit hook)
make flatpak-lint-repo      # flatpak-builder-lint on _flatpak/repo (a release gate; locally may report unmirrored screenshots)
make cargo-sources # regenerate build-aux/cargo-sources.json from Cargo.lock (network required)

make docs-build    # the Zensical docs site into site/, strict, through uv (tools/docs/uv.lock)
make docs-serve    # serve the docs locally with live reload (DOCS_ADDR=IP:PORT to change)

make -s release-version           # the version the tree carries (Cargo.toml [package] version)
make release-bump VERSION=X.Y.Z   # write it into the four version files, no commit (docs/internal/release.md)
make release [VERSION=X.Y.Z] [FLATHUB_BASE=master]  # a whole release, to its Flathub PR; resumable
make release-dry-run [VERSION=X.Y.Z]  # dispatch the dry run of the current branch and watch it
# (no VERSION: the one the Release workflow derives with svu)
make flathub-merge [FLATHUB_BASE=master]  # merge the Flathub PR once Flathub's test build passed
make flathub-promote VERSION=X.Y.Z  # the Flathub master PR of a 1.0.0+ release (beta to stable)
make flathub-pr [VERSION=X.Y.Z] [FLATHUB_BASE=master]  # (re)open the Flathub PRs ("beta master": both)
make flathub-beta [VERSION=X.Y.Z] # create the Flathub beta branch from the passed test build (once)
```

The cargo and Meson targets need the GTK 4, libadwaita and SQLite development files on the host, at
the versions the crate features require (see
[`docs/internal/research/spikes/06-build-and-release.md`](docs/internal/research/spikes/06-build-and-release.md)),
plus Meson, `blueprint-compiler`, gettext and the two validators `meson setup` refuses to run without
(`desktop-file-validate`, `appstreamcli`). SQLite is linked from the system (the GNOME SDK in the
Flatpak) for the GX52 0.7 import. On Ubuntu 26.04:

```bash
sudo apt install libgtk-4-dev libadwaita-1-dev libsqlite3-dev blueprint-compiler meson gettext \
    desktop-file-utils appstream
```

The `flathub-*` targets need `jq`, `curl`, and git and `gh` logins that can push to the Flathub
repository.
The Flatpak targets need `flatpak` with the `org.flatpak.Builder` Flatpak from Flathub;
`cargo-sources` needs `uv` and `curl`; `screenshots` needs `weston` (`sudo apt install weston`)
and `python3` too.

The Makefile pulls shared snippets and scripts from `leinardi/make-common@v1` into `.mk/` and
`scripts/`. They are committed, so a checkout needs no download. To
refresh: `make mk-common-update`, then commit what changed: the fetched files, and the commit they
come from in `.mk/.mk-common-version`, are the pin. Repo-local targets go in their own
`.mk/<fragment>.mk`, listed in the Makefile's `MK_LOCAL_FILES`; never add recipes to the Makefile
itself.

### Generated or vendored: never hand-edit

- The `.mk` fragments of `MK_COMMON_FILES`, the scripts of `MK_COMMON_SCRIPTS` (both in the
  `Makefile`) and `scripts/bootstrap-mk-common.sh`: fetched from make-common (under its MIT license)
  and refreshed with `make mk-common-update`; a change is ported upstream. What is GX52's in them is
  in `build-aux/release.conf` ([`docs/internal/shared-code.md`](docs/internal/shared-code.md)).

## Conventions worth knowing

- Every Rust and shell source, the Makefile and the repo-local `.mk` fragments carry the
  GPL-3.0-or-later header (the IntelliJ `GPL-3.0-or-later` copyright profile), with the year of the
  file's first commit, after any shebang. The `check-license-headers` hook, from make-common, checks
  the whole tree with `.license-headers.conf`; make-common's files are exempt. A Rust file reused
  from another project of the same author adds a provenance comment below the header (`Adapted from
  <repo>/<path> at <commit>, originally <MIT|Apache-2.0>-licensed, Copyright (c) <year> Roberto
  Leinardi`), complete, and never the original licence block.
- The `x52` crate has no GTK dependency: protocol encoding is pure functions over a transport
  trait, so it is unit-tested without a device or a display.
- Nothing blocks the GTK main thread. USB transfers, evdev reads and file I/O run on the device
  service's worker or in async tasks; the UI talks to them through channels.
- Every user-visible string is translatable from the first commit, and every interactive widget
  has an accessible label.
- Every catalog in `po/` is complete: a change to a string runs `make i18n-update` and translates it
  in every language of `po/LINGUAS`, in the same change. Never run Meson's `gx52-pot` and
  `gx52-update-po`: they extract other messages (`scripts/i18n.sh`).
- The app ID is `com.leinardi.gx52`; development builds use `com.leinardi.gx52.Devel` so both
  can be installed side by side.
- Prose in Markdown wraps at 100 columns (markdownlint in `make check`).
- CI may skip only the advisory audit: on a pull request that changes no dependency input, as
  gh-composite-actions' `ci-changes` decides from the base commit's `.github/ci-changes.rules`, and
  on every push or dispatch, where the release gate and the weekly scan run it instead. Anything it
  cannot judge runs the audit, and `ci-result` accepts the skip only on an explicit `false`. A new
  top-level file needs a rule (`meta/tests/ci_wiring.rs`).
- Only `main` saves a build cache in CI, since every pull request can restore it: one Flatpak entry
  is about 2.5 GB of the 10 GB GitHub keeps.

## Project skills

Skills live in `.agents/skills/` (symlinked as `.claude/skills`). Load them before the work, not
after review:

- `adversarial-review` — for any review request ("review my diff", "is this ready to merge").

For Rust and GTK code, also load the user-level `gtk-rs-development` and `rust-best-practices`
skills (and `gtk-rs-review` / `rust-review` when reviewing).

## Quality rules not enforced by tooling

- **Reuse before writing.** Check the workspace for an existing helper before adding one, and
  check the reference projects (swarm-device-access, swarm-scheduler-exporter) for a component
  that can be adapted with its provenance comment instead of rewritten.
- **Never guess at the device.** A command is only sent to a device whose vendor and product ID
  are known, and only commands the protocol documentation lists; an unknown or unsupported
  capability is hidden in the UI, never tried.
- **Deletion smell.** Removing a user-visible surface (a setting, a profile field, a CLI option, a
  documented behaviour) and flipping its test to assert absence needs a line in `README.md` or
  `docs/**` that retires it; a commit message is not enough.
- **Suppressions show their work.** A new `#[expect(...)]` or `# shellcheck disable=` explains
  why the fix does not apply here, not which rule fired; `#[expect]` carries it in
  `reason = "..."`.

## Validation matrix

Run before considering an edit done. `make check` applies to every row.

| You edited | Run |
| --- | --- |
| `**/*.rs`, `clippy.toml`, `rustfmt.toml` | `make verify`, then `make check-stage` |
| a `Cargo.toml`, `Cargo.lock` or `deny.toml` (`meta/` included), `rust-toolchain.toml` | `make verify`, `make rust-deny` (network) |
| `**/*.blp`, `meson.build`, `meson.options`, `data/**`, `po/**` | `make meson-test`, `make check` (blueprint and meson format hooks); `make meson-run` when the change is visible |
| a translatable string, `po/**`, `scripts/i18n.sh` | `make i18n-update`, then `make meson-test` and `cargo test --manifest-path meta/Cargo.toml --locked --test translations`; `make locale-screenshots LOCALE=<tag>` for a changed translation, and look at the pages it is on |
| `build-aux/*.json` | `make flatpak-lint-manifest`, `make flatpak-build` (which runs the tests; `make flatpak-install` does not) |
| `.license-headers.conf` | `pre-commit run check-license-headers --all-files --verbose` |
| `build-aux/release.conf`, `build-aux/flathub/**`, the fetched make fragments and scripts (`make mk-common-update`) | `cargo test --manifest-path meta/Cargo.toml --locked --test release_conf`, `make help`; `make release-bump VERSION=X.Y.Z` on a scratch clone; when `flathub-release.sh` changed, once against a bare mirror of the Flathub repository (`FLATHUB_URL=<mirror.git> FLATHUB_DIR=<scratch> scripts/flathub-release.sh pr X.Y.Z master`) |
| `meta/**` | `make verify` |
| `meson.build`, `data/com.leinardi.gx52.metainfo.xml.in.in` (the version) | `cargo test --manifest-path meta/Cargo.toml --locked --test version` |
| `.github/ci-changes.rules` | `cargo test --manifest-path meta/Cargo.toml --locked --test ci_wiring`; a `none` rule must be for a path `make rust-deny` does not read |
| `.pre-commit-config.yaml`, `Makefile`, `.mk/**` | `make check`, `cargo test --manifest-path meta/Cargo.toml --locked` (vacuous flags, whole-tree hooks), `make help` |
| `.github/workflows/**` | `pre-commit run actionlint --all-files`, `cargo test --manifest-path meta/Cargo.toml --locked` (Rust pins, vacuous flags, required gates, skipped hooks and jobs, caches, release wiring); `make release-dry-run` for the release ones |
| `scripts/hooks/rustfmt-on-edit.sh` | shellcheck (in `make check`); run it once by editing a `.rs` file in Claude Code |
| `src/screenshots/**` (fixtures included), `scripts/screenshots.sh`, `.mk/screenshots.mk`, the metainfo `<screenshots>` | `make verify`, `make screenshots`, `make demo` and watch the video when the demo changed, `make locale-screenshots LOCALE=<tag>` when `capture/locale.rs` or the script changed, then look at every changed PNG in `data/screenshots/` and `cargo test --manifest-path meta/Cargo.toml --locked --test screenshots` |
| `README.md`, `docs/**/*.md`, other Markdown | `pre-commit run markdownlint-cli2 --all-files` (relative links and fragments, prose wrapped at 100 columns; without `--all-files`, pre-commit hides unstaged edits from the hook) |
| `.agents/skills/**` | the Markdown row |

## Pull request reviews

[ai-code-review](https://github.com/leinardi/ai-code-review) reviews every pull request with Claude
(`.github/workflows/ai-review.yaml`, settings in `.ai-code-review.yaml`; the versions on `main`
count). The App `leinardi-ai-review-public` posts the results. It replaces CodeRabbit: do not comment
`@coderabbitai` any more.

- **It starts by itself** when a pull request is opened, marked ready or pushed to. Comment `/review`,
  with nothing else in the comment, to get a review again or after a failed one. Every review uses the
  maintainer's Claude plan, so push finished work, not every small step.
- **One comment is the summary**, edited after each round: the result, the open findings and a prompt
  with all of them. New findings on the diff also get inline comments. Older reviews are hidden.
- **Check each finding against the code.** Fix it, or answer in its conversation why it does not hold:
  the next round reads the answer. Conversations about fixed findings are resolved automatically.
- **The required check `ai-code-review (main)`** is green when nothing blocks the merge, yellow while
  there is no result, and red for blocking findings or a failed review; its text gives the reason.
- **Approvals:** the App approves the maintainer's pull requests when nothing blocks them. It never
  approves those of bots, such as Dependabot, or from forks: they get the comment, the check and,
  where something blocks, a request for changes, and the maintainer decides. A fork's pull request
  needs a `/review` from the maintainer for each commit.
- A push makes the approval outdated, and a pull request has to be up to date with `main`: update it
  once, right before the merge.

## Commit messages

All commits MUST be Conventional Commits 1.0.0 **with a scope**:
`<type>(<scope>)[!]: <description>`, optional blank-line body and footers. Enforced by the
`conventional-pre-commit` `commit-msg` hook (`--force-scope`). Types: `feat`, `fix`, `docs`,
`test`, `refactor`, `perf`, `build`, `ci`, `chore`, `style`, `revert`. Breaking changes use `!`
before `:` or a `BREAKING CHANGE:` footer. Examples: `fix(mfd): clamp clock offsets`,
`ci(dependabot): group cargo updates`.

Release versions are derived by `svu` from the commits since the last tag, so a wrong type ships a
wrong version.

| Release | Commit | Example |
| --- | --- | --- |
| major | any type with `!` before the colon, or a `BREAKING CHANGE:` footer | `feat(profiles)!: drop the v1 schema` |
| minor | `feat` | `feat(leds): add a blink editor` |
| patch | `fix` | `fix(device): reopen after resume` |
| none | everything else: `perf`, `refactor`, `build`, `ci`, `chore`, `docs`, `style`, `test`, `revert` | `docs(protocol): ...` |

The highest bump among the commits wins; with only "none" commits since the last tag, a release
with no version fails with "nothing to bump".

**Pick the type by whether the change should ship, not by what kind of change it is.** Anything
that changes the shipped application and that users should receive is `fix` (or `feat`), even when
it is a performance improvement, a refactor or a revert. Use `perf`, `refactor`, `style` and
`revert` only when the commit is deliberately not meant to trigger a release on its own. A `revert`
of a shipped `feat` or `fix` is itself a `fix`. `svu` matches `feat`/`fix` anywhere in the subject
(e.g. `prefix:` counts as `fix:`), so avoid a word ending in `feat` or `fix` directly before a colon
in other subjects. PRs land as merge commits, so every commit counts, not just the PR title.

A note users need beyond the subject (a compatibility warning, say) goes into a `Release-Note:
<text>` trailer of the commit, which the generated release notes list after the subjects
([`docs/internal/release.md`](docs/internal/release.md#release-notes)). Never edit the notes by
hand.
