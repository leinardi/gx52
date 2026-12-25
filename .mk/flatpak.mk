#
# MIT License
#
# Copyright (c) 2026 Roberto Leinardi
#
# Permission is hereby granted, free of charge, to any person obtaining a copy
# of this software and associated documentation files (the "Software"), to deal
# in the Software without restriction, including without limitation the rights
# to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
# copies of the Software, and to permit persons to whom the Software is
# furnished to do so, subject to the following conditions:
#
# The above copyright notice and this permission notice shall be included in all
# copies or substantial portions of the Software.
#
# THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
# IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
# FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
# AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
# LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
# OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
# SOFTWARE.
#

ifndef MK_COMMON_FLATPAK_INCLUDED
MK_COMMON_FLATPAK_INCLUDED := 1

# The Flatpak builds of a Rust application. Every builder and linter call goes through the
# org.flatpak.Builder Flatpak (flatpak-builder and flatpak-builder-lint at Flathub's versions), which
# needs --disable-rofiles-fuse. It expects two manifests: build-aux/APP_ID.Devel.json builds from the
# checkout with the network allowed during the build (cargo fetches the crates) and runs the tests;
# build-aux/APP_ID.json is the offline, Flathub-style build, whose crates come from the generated
# build-aux/cargo-sources.json. With --ccache the Devel build can keep cargo's home and target
# directory in .flatpak-builder/ccache, so a rebuild compiles the workspace crates only.

# The application: APP_ID, MODULE and the rest of build-aux/release.conf (plain KEY=value lines; the
# README, "The release configuration"). Without the file only the targets that need a key fail.
# A FLATHUB_BASE from the environment wins over the file's, as one on the command line does.
ifeq ($(origin FLATHUB_BASE),environment)
override FLATHUB_BASE := $(FLATHUB_BASE)
endif
# make would take what the scripts refuse (a key set twice, or one that does not exist), so the scripts'
# own reader checks the file first, and without that script make does not read it at all.
ifneq ($(wildcard $(REPO_ROOT)/build-aux/release.conf),)
ifeq ($(wildcard $(REPO_ROOT)/scripts/release-conf.sh),)
MK_RELEASE_CONF_UNCHECKED := 1
else
ifeq ($(origin MK_RELEASE_CONF_PROBLEM),undefined)
MK_RELEASE_CONF_PROBLEM := $(shell bash "$(REPO_ROOT)/scripts/release-conf.sh" 2>&1 >/dev/null)
endif
ifneq ($(MK_RELEASE_CONF_PROBLEM),)
$(error $(MK_RELEASE_CONF_PROBLEM))
endif
include $(REPO_ROOT)/build-aux/release.conf
endif
endif
release_conf = $(if $(MK_RELEASE_CONF_UNCHECKED),$(error add release-conf.sh to MK_COMMON_SCRIPTS: it checks build-aux/release.conf))$(or $($(1)),$(error build-aux/release.conf does not set $(1)))

FLATPAK ?= flatpak
FLATPAK_BUILDER ?= $(FLATPAK) run org.flatpak.Builder
FLATPAK_BUILDER_LINT ?= $(FLATPAK) run --command=flatpak-builder-lint org.flatpak.Builder
UV ?= uv
# The installation flatpak-builder installs the build dependencies into and reads them from. CI
# passes --system: its container ships the SDK in the system installation, which a --user build does
# not see.
FLATPAK_INSTALLATION ?= --user

FLATPAK_STABLE_ID = $(call release_conf,APP_ID)
FLATPAK_DEVEL_ID = $(FLATPAK_STABLE_ID).Devel
FLATPAK_STABLE_MANIFEST = build-aux/$(FLATPAK_STABLE_ID).json
FLATPAK_DEVEL_MANIFEST = build-aux/$(FLATPAK_DEVEL_ID).json
FLATPAK_MANIFESTS = $(FLATPAK_STABLE_MANIFEST) $(FLATPAK_DEVEL_MANIFEST)
FLATPAK_DIR ?= _flatpak
FLATPAK_REPO := $(FLATPAK_DIR)/repo
FLATPAK_BUNDLE = $(FLATPAK_DIR)/$(FLATPAK_DEVEL_ID).flatpak
FLATPAK_BUILDER_ARGS := $(FLATPAK_INSTALLATION) --force-clean --disable-rofiles-fuse --ccache \
    --install-deps-from=flathub --repo=$(FLATPAK_REPO)

# flatpak-cargo-generator.py from flatpak-builder-tools, pinned by commit and checked by digest
# before it runs. It declares its Python dependencies inline, so uv runs it without a virtualenv.
CARGO_SOURCES := build-aux/cargo-sources.json
CARGO_GENERATOR_COMMIT := 41c20aa10819cdb2a4f3ca171758a96d1955c018
CARGO_GENERATOR_SHA256 := 0a2db6be87d75910facef28ab46d4d6460802e8419ab850d0caa6a364d26b380
CARGO_GENERATOR_URL := https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/$(CARGO_GENERATOR_COMMIT)/cargo/flatpak-cargo-generator.py
CARGO_GENERATOR := $(FLATPAK_DIR)/tools/flatpak-cargo-generator-$(CARGO_GENERATOR_COMMIT).py

.PHONY: flatpak-build
flatpak-build: ## Build the Devel Flatpak into _flatpak/repo (runs its tests inside the SDK)
	$(FLATPAK_BUILDER) $(FLATPAK_BUILDER_ARGS) $(FLATPAK_DIR)/build $(FLATPAK_DEVEL_MANIFEST)

# An install for trying the application skips the tests, which flatpak-build runs.
FLATPAK_TESTS ?= 0
FLATPAK_INSTALL_TEST_ARGS := $(if $(filter 1,$(FLATPAK_TESTS)),,--disable-tests)

.PHONY: flatpak-install
flatpak-install: ## Build the Devel Flatpak and install it for the user, without its tests (FLATPAK_TESTS=1 runs them)
	$(FLATPAK_BUILDER) $(FLATPAK_BUILDER_ARGS) $(FLATPAK_INSTALL_TEST_ARGS) --install $(FLATPAK_DIR)/build $(FLATPAK_DEVEL_MANIFEST)

.PHONY: flatpak-bundle
flatpak-bundle: flatpak-build ## Export the Devel build as a single-file bundle in _flatpak
	$(FLATPAK) build-bundle $(FLATPAK_REPO) $(FLATPAK_BUNDLE) $(FLATPAK_DEVEL_ID)

# The stable manifest lists cargo-sources.json, so the linter needs it to read that manifest.
.PHONY: flatpak-lint-manifest
flatpak-lint-manifest: $(CARGO_SOURCES) ## Lint the stable and Devel manifests with flatpak-builder-lint
	@set -e; for manifest in $(FLATPAK_MANIFESTS); do \
		echo "flatpak-builder-lint manifest $$manifest"; \
		$(FLATPAK_BUILDER_LINT) manifest "$$manifest"; \
	done

# The repository check wants the metainfo screenshots mirrored, which a local Devel build does not
# do, so locally it may still report them.
.PHONY: flatpak-lint-repo
flatpak-lint-repo: ## Lint the repository flatpak-build exported (locally the screenshots may be reported unmirrored)
	@test -d $(FLATPAK_REPO) || { echo "$(FLATPAK_REPO) does not exist; run make flatpak-build first" >&2; exit 1; }
	$(FLATPAK_BUILDER_LINT) repo $(FLATPAK_REPO)

# The Flathub-style build from a clean state directory, so nothing comes from a cache. Its build
# phase has no network (only flatpak-builder's download phase fetches sources), so it proves
# cargo-sources.json is enough for an offline build. FLATPAK_STABLE_CHECK, a command of the
# repository's own, then checks the build directory it is given.
FLATPAK_STABLE_STATE := $(FLATPAK_DIR)/stable-state
FLATPAK_STABLE_BUILD := $(FLATPAK_DIR)/stable-build
FLATPAK_STABLE_CHECK ?=

.PHONY: flatpak-build-stable
flatpak-build-stable: $(CARGO_SOURCES) ## Build the stable manifest offline from a clean state, then run FLATPAK_STABLE_CHECK on it
	rm -rf $(FLATPAK_STABLE_STATE)
	$(FLATPAK_BUILDER) $(FLATPAK_INSTALLATION) --force-clean --disable-rofiles-fuse --install-deps-from=flathub \
	    --state-dir=$(FLATPAK_STABLE_STATE) $(FLATPAK_STABLE_BUILD) $(FLATPAK_STABLE_MANIFEST)
	$(if $(FLATPAK_STABLE_CHECK),$(FLATPAK_STABLE_CHECK) $(FLATPAK_STABLE_BUILD))

$(CARGO_GENERATOR):
	mkdir -p $(@D)
	curl -fsSL --retry 3 -o $@.download $(CARGO_GENERATOR_URL)
	echo "$(CARGO_GENERATOR_SHA256)  $@.download" | sha256sum --check --quiet
	mv $@.download $@

$(CARGO_SOURCES): Cargo.lock $(CARGO_GENERATOR)
	$(UV) run --script $(CARGO_GENERATOR) Cargo.lock -o $@

.PHONY: cargo-sources
cargo-sources: $(CARGO_SOURCES) ## Regenerate build-aux/cargo-sources.json from Cargo.lock (network required)

endif  # MK_COMMON_FLATPAK_INCLUDED
