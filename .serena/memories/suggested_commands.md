# Suggested Commands

- `make help` lists all targets.
- `make verify`: rust build, fmt check, clippy, tests (meta included), rustdoc, meson test.
- `make check` (all files) / `make check-stage` (staged): pre-commit, the authoritative gate.
- `make pre-commit-install`: pre-commit and commit-msg hooks.
- `make rust-fmt`, `make rust-clippy`, `make rust-test`; single meta test: `cargo test
  --manifest-path meta/Cargo.toml --locked --test <name>` (e.g. `ci_gates`, `toolchain`, `version`).
- `make meson-setup` (once), `make meson-compile`, `make meson-test`, `make meson-run`.
- `make flatpak-install` then `flatpak run com.leinardi.gx52.Devel`; `make flatpak-lint-manifest`.
- `meta/` is its own workspace: bare `cargo` at the root skips it; make targets run both.
- Network: `make rust-deny`, `make audit-deps`, `make cargo-sources`. Offline, without the
  advisories: `make rust-deny-offline` (after `cargo fetch --locked` in both workspaces).
