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

ifndef MK_COMMON_MESON_INCLUDED
MK_COMMON_MESON_INCLUDED := 1

# A Rust application as Meson builds it on the host, in its Devel profile: Meson drives cargo, compiles
# the Blueprint templates, the GResource bundle and the GSettings schema, and its tests validate the
# desktop file, the metainfo and the schema next to cargo test. The host needs what the application's
# meson.build asks for.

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

MESON ?= meson
MESON_BUILD_DIR ?= _build
MESON_SETUP_ARGS ?= -Dprofile=development
# What meson-run starts, relative to the build directory.
MESON_RUN ?= ./src/$(call release_conf,MODULE)

# The configured build directory. Meson reconfigures itself when a meson.build changes, so setup
# runs once per directory.
$(MESON_BUILD_DIR)/build.ninja:
	$(MESON) setup $(MESON_BUILD_DIR) $(MESON_SETUP_ARGS)

.PHONY: meson-setup
meson-setup: $(MESON_BUILD_DIR)/build.ninja ## Configure the Devel build in _build (MESON_BUILD_DIR)

.PHONY: meson-compile
meson-compile: meson-setup ## Build the Devel application with Meson
	$(MESON) compile -C $(MESON_BUILD_DIR)

.PHONY: meson-test
meson-test: meson-setup ## Run meson test (cargo test; desktop file, metainfo and schema validation)
	$(MESON) test -C $(MESON_BUILD_DIR) --print-errorlogs

.PHONY: meson-run
meson-run: meson-compile ## Run the Devel build uninstalled with meson devenv (build-dir resources and schema)
	$(MESON) devenv -C $(MESON_BUILD_DIR) $(MESON_RUN)

.PHONY: meson-install
meson-install: meson-compile ## Install the Devel build into its prefix (DESTDIR honoured)
	$(MESON) install -C $(MESON_BUILD_DIR)

endif  # MK_COMMON_MESON_INCLUDED
