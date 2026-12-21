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

ifndef MK_COMMON_FLATHUB_INCLUDED
MK_COMMON_FLATHUB_INCLUDED := 1

# The maintainer's pull requests to the application's Flathub repository, through
# scripts/flathub-release.sh (list it and what it needs in MK_COMMON_SCRIPTS). The clone lives in
# FLATHUB_DIR (ignore it in git; it is cloned on demand); each target pushes a branch with the
# maintainer's git login and opens or updates its pull request with gh. VERSION defaults to the
# version the tree carries, which after a release's merge is the released one. Needs app-release.mk
# for that default.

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
FLATHUB_VERSION = $(or $(VERSION),$(shell $(MAKE) -s --no-print-directory release-version))

.PHONY: flathub-pr
flathub-pr: ## Push the Flathub branch of release VERSION into each FLATHUB_BASE (beta, master or "beta master") and open its PR
	@for base in $(call release_conf,FLATHUB_BASE); do \
		FLATHUB_DIR="$(FLATHUB_DIR)" scripts/flathub-release.sh pr "$(FLATHUB_VERSION)" "$$base" || exit 1; \
	done

.PHONY: flathub-merge
flathub-merge: ## Wait for Flathub's test build of the open FLATHUB_BASE PR, then merge it on confirmation
	FLATHUB_DIR="$(FLATHUB_DIR)" scripts/flathub-release.sh merge "$(call release_conf,FLATHUB_BASE)"

.PHONY: flathub-beta
flathub-beta: ## Create the Flathub beta branch from the passed test build of VERSION (once)
	FLATHUB_DIR="$(FLATHUB_DIR)" scripts/flathub-release.sh beta "$(FLATHUB_VERSION)"

.PHONY: flathub-promote
flathub-promote: ## Open the Flathub master PR of release VERSION, 1.0.0 or later (promotion to stable)
	@version="$(FLATHUB_VERSION)"; \
	case "$$version" in 0.*) echo "$$version is a 0.x release: it never goes to master, Flathub's stable" >&2; exit 1 ;; esac; \
	FLATHUB_DIR="$(FLATHUB_DIR)" scripts/flathub-release.sh pr "$$version" master

endif  # MK_COMMON_FLATHUB_INCLUDED
