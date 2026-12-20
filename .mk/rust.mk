#
# Copyright 2026 Roberto Leinardi.
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# Adapted from swarm-device-access/.mk/rust.mk at 4cd31c4cea79, originally Apache-2.0-licensed,
# Copyright (c) 2026 Roberto Leinardi.
#

ifndef MK_LOCAL_RUST_INCLUDED
MK_LOCAL_RUST_INCLUDED := 1

# Local snippet (NOT part of make-common): the two Cargo workspaces, the application's (gx52, x52)
# and the meta-tests' (meta/, excluded from the root one so its dependencies never enter the
# application's Cargo.lock). Every target runs in both, and every lint and test command runs
# workspace-wide, so every member is held to the same lints and tests: a command scoped to one
# package would leave the others unchecked. --locked everywhere: Cargo.lock is the pin, and a
# command that rewrote it would test a dependency graph nobody reviewed.
#
# These targets drive cargo directly, for the fast edit-compile-lint loop. They need the GTK 4 and
# libadwaita development files on the host; the application itself is built by Meson (meson.mk),
# which sets the constants of src/config.rs through the environment and builds the GResource
# bundle before invoking cargo.

CARGO ?= cargo
META_MANIFEST := meta/Cargo.toml

.PHONY: rust-build
rust-build: ## Build the Rust workspaces with cargo (Meson builds the installable app)
	$(CARGO) build --workspace --all-targets --all-features --locked
	$(CARGO) build --manifest-path $(META_MANIFEST) --workspace --all-targets --all-features --locked

.PHONY: rust-test
rust-test: ## Run the Rust tests, meta-tests included
	$(CARGO) test --workspace --locked
	$(CARGO) test --manifest-path $(META_MANIFEST) --workspace --locked

.PHONY: rust-clippy
rust-clippy: ## Lint the Rust workspaces with clippy, warnings as errors
	$(CARGO) clippy --workspace --all-targets --all-features --locked -- -D warnings
	$(CARGO) clippy --manifest-path $(META_MANIFEST) --workspace --all-targets --all-features --locked -- -D warnings

.PHONY: rust-fmt
rust-fmt: ## Format the Rust code
	$(CARGO) fmt --all
	$(CARGO) fmt --manifest-path $(META_MANIFEST) --all

.PHONY: rust-fmt-check
rust-fmt-check: ## Fail if the Rust code needs formatting
	$(CARGO) fmt --all --check
	$(CARGO) fmt --manifest-path $(META_MANIFEST) --all --check

# Two targets, because CI runs each where its dependencies are: the application's inside the GNOME SDK
# (sdk-checks), the meta-tests' on the bare runner (meta).
.PHONY: rust-doc
rust-doc: rust-doc-app rust-doc-meta ## Check Rust documentation, warnings as errors

.PHONY: rust-doc-app
rust-doc-app:
	RUSTDOCFLAGS="$(RUSTDOCFLAGS) -D warnings" $(CARGO) doc --workspace --all-features --no-deps --locked

.PHONY: rust-doc-meta
rust-doc-meta:
	RUSTDOCFLAGS="$(RUSTDOCFLAGS) -D warnings" $(CARGO) doc --manifest-path $(META_MANIFEST) --workspace --all-features --no-deps --locked

.PHONY: rust-deny
rust-deny: ## Check Rust dependencies with cargo-deny (advisories, licences, bans, sources; network required)
	$(CARGO) deny --workspace check
	$(CARGO) deny --manifest-path $(META_MANIFEST) --workspace check

# Without the advisories, so one published against an untouched crate cannot fail an unrelated
# change: CI runs this on every change, and rust-deny where the dependencies change. --frozen (as
# --locked and --offline) makes a cold cache fail rather than fetch, so both locks are fetched first.
.PHONY: rust-deny-offline
rust-deny-offline: ## Check licences, bans and sources with cargo-deny (no advisories; offline: run cargo fetch --locked in both workspaces first)
	$(CARGO) deny --frozen --workspace check bans licenses sources
	$(CARGO) deny --frozen --manifest-path $(META_MANIFEST) --workspace check bans licenses sources

# rust-deny stays out of verify-rust: its advisories need the network, as audit-deps does.
.PHONY: verify-rust
verify-rust: rust-build rust-fmt-check rust-clippy rust-test rust-doc ## Verify the Rust code (build, fmt, clippy, tests, docs)

endif  # MK_LOCAL_RUST_INCLUDED
