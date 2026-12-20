#!/usr/bin/env bash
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
# Reads build-aux/release.conf, the one file that tells the release scripts and the meson, flatpak,
# flathub and app-release snippets which application they work on. It holds plain KEY=value lines, so
# that make can include it and bash can read it, with blank lines and lines that start with a #:
#
#   APP_ID         the application ID: the names of the manifests, the metainfo and the Flathub
#                  repository derive from it
#   MODULE         the Cargo package, the Flatpak module and the prefix of the Flathub branches
#   REPOSITORY     the GitHub repository, OWNER/NAME
#   FLATHUB_BASE   the Flathub branch a release goes to by default: beta or master
#   PRE_STABLE     the 0.x versions allowed before the first stable one: 0 for any, 0.99 for 0.99.x
#   FIRST_STABLE   the first stable version: 1.0.0, or 1.0.x where a patch may replace a 1.0.0 whose
#                  publication failed before its tag
#   LEGACY_FLOOR   optional: the last release of an application this one replaces, published without
#                  a v tag; its <release> entries, up to this version, are always kept
#
# A line that is anything else, an unknown or repeated key, a value that cannot be one and a missing
# key are errors, so a typo never becomes a default.
#
# Sourced, it defines load_release_conf ROOT, which sets the variables above for the repository at
# ROOT, or ends the script, and payload_file_allowed, the layout of a Flathub payload. Run, it checks the file of its own repository and prints its lines, for a
# workflow's outputs.
#
# Usage: scripts/release-conf.sh

load_release_conf() {
	local LC_ALL=C
	local file="$1/build-aux/release.conf" line key value pattern number=0 seen=" "
	conf_die() {
		echo "release-conf: $*" >&2
		exit 1
	}
	[[ -f "${file}" ]] || conf_die "${file} does not exist; it names the application (make-common's README, \"The release configuration\")"
	# Never what the environment happens to hold. The scripts that source this file read them.
	# shellcheck disable=SC2034
	APP_ID="" MODULE="" REPOSITORY="" FLATHUB_BASE="" PRE_STABLE="" FIRST_STABLE="" LEGACY_FLOOR=""
	while IFS= read -r line || [[ -n "${line}" ]]; do
		((number += 1))
		[[ -n "${line}" && "${line}" != "#"* ]] || continue
		[[ "${line}" =~ ^([A-Z_]+)=([A-Za-z0-9._/-]+)$ ]] ||
			conf_die "build-aux/release.conf:${number}: not a KEY=value line, unquoted and with no blank: ${line}"
		key="${BASH_REMATCH[1]}"
		value="${BASH_REMATCH[2]}"
		case "${key}" in
		APP_ID) pattern='^[A-Za-z_][A-Za-z0-9_-]*(\.[A-Za-z_][A-Za-z0-9_-]*){2,}$' ;;
		MODULE) pattern='^[a-z][a-z0-9_-]*$' ;;
		REPOSITORY) pattern='^[A-Za-z0-9-]+/[A-Za-z0-9._-]+$' ;;
		FLATHUB_BASE) pattern='^(beta|master)$' ;;
		PRE_STABLE) pattern='^0(\.(0|[1-9][0-9]*))?$' ;;
		FIRST_STABLE) pattern='^1\.0\.[0x]$' ;;
		LEGACY_FLOOR) pattern='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' ;;
		*) conf_die "build-aux/release.conf:${number}: unknown key ${key}" ;;
		esac
		[[ "${seen}" != *" ${key} "* ]] || conf_die "build-aux/release.conf:${number}: ${key} is set twice"
		[[ "${value}" =~ ${pattern} ]] || conf_die "build-aux/release.conf:${number}: ${key} cannot be '${value}'"
		seen+="${key} "
		printf -v "${key}" '%s' "${value}"
	done <"${file}"
	for key in APP_ID MODULE REPOSITORY FLATHUB_BASE PRE_STABLE FIRST_STABLE; do
		[[ "${seen}" == *" ${key} "* ]] || conf_die "build-aux/release.conf does not set ${key}"
	done
}

# A path in a Flathub payload: relative, its components made of these characters and never starting
# with a dot, so no .., no .git, no hidden file; a directory entry may end in a slash.
# shellcheck disable=SC2034
PAYLOAD_PATH='^[A-Za-z0-9_+-][A-Za-z0-9._+-]*(/[A-Za-z0-9_+-][A-Za-z0-9._+-]*)*/?$'

# Whether the payload may hold the file $1: the manifest and cargo-sources.json at the top, anything
# else under modules/ or patches/. One rule for flathub-manifest.sh, which writes a payload before the
# tag, and flathub-release.sh, which refuses one after it.
payload_file_allowed() {
	local LC_ALL=C
	[[ "$1" =~ ${PAYLOAD_PATH} ]] &&
		[[ "$1" == "${APP_ID}.json" || "$1" == cargo-sources.json || "$1" == modules/* || "$1" == patches/* ]]
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
	set -euo pipefail
	load_release_conf "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
	for key in APP_ID MODULE REPOSITORY FLATHUB_BASE PRE_STABLE FIRST_STABLE LEGACY_FLOOR; do
		echo "${key}=${!key}"
	done
fi
