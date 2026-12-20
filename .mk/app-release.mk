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

ifndef MK_COMMON_APP_RELEASE_INCLUDED
MK_COMMON_APP_RELEASE_INCLUDED := 1

# The release of a Meson-built Rust application (scripts/app-release-bump.sh, scripts/release.sh; list
# them and what they need in MK_COMMON_SCRIPTS). release-version and release-bump are the two commands
# the Release workflow gives gh-reusable-workflows' version-bump-pr and release-on-merge:
# release-version prints the version the tree carries, the root package's in Cargo.toml (make -s keeps
# make's own lines out of it), and release-bump writes a new one into the four files that carry it and
# never commits.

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

FLATHUB_DIR ?= $(REPO_ROOT)/_flathub

.PHONY: release-version
release-version: ## Print the version the tree carries (Cargo.toml [package] version)
	@awk '/^\[/ { in_table = ($$0 == "[package]") } \
		in_table && /^version = "[^"]*"$$/ { gsub(/^version = "|"$$/, ""); print; n++ } \
		END { if (n != 1) { print "Cargo.toml: expected one [package] version, found " n + 0 > "/dev/stderr"; exit 1 } }' \
		Cargo.toml

.PHONY: release-bump
release-bump: ## Write VERSION=X.Y.Z into Cargo.toml, Cargo.lock, meson.build and the metainfo (no commit)
	@test -n "$(VERSION)" || { echo "usage: make release-bump VERSION=X.Y.Z" >&2; exit 1; }
	scripts/app-release-bump.sh "$(VERSION)"

# release drives a whole release with the maintainer's gh login: it resumes where a previous run
# stopped, so after a failure it is run again, unchanged, once the cause is fixed. FLATHUB_BASE picks
# the Flathub branches (beta, master or "beta master"); FLATHUB=none stops at the published release,
# with no Flathub lookup or write. With no VERSION, which needs a stable release already, the version
# is the one the Release workflow derives with svu from the Conventional Commits since the last
# release, read back from the bump pull request it opens; a run that stopped before the release was
# published resumes without VERSION too. release-dry-run dispatches the dry run of the current branch.
FLATHUB ?=

.PHONY: release
release: ## Release [VERSION=X.Y.Z] end to end, with its Flathub PR into FLATHUB_BASE unless FLATHUB=none (resumable)
	FLATHUB="$(FLATHUB)" FLATHUB_DIR="$(FLATHUB_DIR)" scripts/release.sh "$(VERSION)" "$(call release_conf,FLATHUB_BASE)"

.PHONY: release-dry-run
release-dry-run: ## Dispatch the release dry run of [VERSION=X.Y.Z] (none = derived by svu) on the current branch
	scripts/release.sh "$(VERSION)" --dry-run

endif  # MK_COMMON_APP_RELEASE_INCLUDED
