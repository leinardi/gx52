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
# Writes a release version into the four files of a Meson-built Rust application that carry it: the
# root package's `[package] version` in Cargo.toml, its Cargo.lock entry, the `version:` of
# meson.build's project() and a new top `<release>` of data/APP_ID.metainfo.xml.in.in (APP_ID from
# build-aux/release.conf, scripts/release-conf.sh). Called by the application's Release workflow
# (gh-reusable-workflows' version-bump-pr) as `make release-bump VERSION="$RELEASE_VERSION"`, or by
# hand on a scratch clone; it never commits.
#
# Usage: scripts/app-release-bump.sh X.Y.Z
#
# The version must be strict X.Y.Z, higher than every release (the `vX.Y.Z` tags, the tags without
# `v` of an application this one replaces, and LEGACY_FLOOR) and higher than the version Cargo.toml
# carries. Who chose it (explicit, or svu after 1.0.0) is not visible here:
# scripts/release-policy.sh enforces that rule before the version is resolved.
#
# The new `<release>` describes the `feat` and `fix` subjects since the newest `vX.Y.Z` tag, then
# the `Release-Note:` trailers of every commit since that tag. Two releases can have a text of their
# own instead, one item a line:
#
#   - the first release (no `v` tag yet): build-aux/release-notes/first.txt, else "Initial release";
#   - the first stable one (the first of major 1 or higher): build-aux/release-notes/first-stable.txt,
#     else the notes it would have anyway.
#
# A `<release>` whose `vX.Y.Z` tag does not exist (its bump was merged, its gate failed, it was never
# published) is removed; the entries up to LEGACY_FLOOR always stay. The date is today in UTC, or the
# day of SOURCE_DATE_EPOCH when that is set.
#
# It refuses a tree with any uncommitted change to a tracked file, and every check on the inputs
# runs before the first write. After writing it fails when anything but the four files changed, or
# when Cargo.lock changed more than the root package's version line, and then restores the tree.

set -euo pipefail

die() {
	echo "release-bump: $*" >&2
	exit 1
}

# Set once the files are written: from then on any failure, a refusal or an unexpected error,
# restores every tracked file (the tree was clean before the write), so a failed bump never leaves
# a half-written tree.
WRITTEN=""
tmp_dir=""
finish() {
	local status=$?
	if [[ "${status}" -ne 0 && -n "${WRITTEN}" ]]; then
		git checkout --quiet -- .
		echo "release-bump: the tracked files are restored" >&2
	fi
	if [[ -n "${tmp_dir}" ]]; then
		rm -rf "${tmp_dir}"
	fi
	exit "${status}"
}
trap finish EXIT

SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/release-conf.sh
source "${SCRIPTS}/release-conf.sh"
load_release_conf "${SCRIPTS}/.."

CARGO="${CARGO:-cargo}"
STRICT='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'
CARGO_MANIFEST=Cargo.toml
CARGO_LOCK=Cargo.lock
MESON_BUILD=meson.build
METAINFO="data/${APP_ID}.metainfo.xml.in.in"
NOTES_DIR=build-aux/release-notes
FILES=("${CARGO_LOCK}" "${CARGO_MANIFEST}" "${METAINFO}" "${MESON_BUILD}")

[[ $# -eq 1 ]] || die "usage: app-release-bump.sh X.Y.Z"
VERSION="$1"
[[ "${VERSION}" =~ ${STRICT} ]] ||
	die "the version must be X.Y.Z with no leading zeros, no pre-release and no build metadata (got '${VERSION}')"
command -v "${CARGO}" >/dev/null || die "cargo is not on PATH"

ROOT="$(git rev-parse --show-toplevel)"
cd "${ROOT}"
[[ -z "$(git status --porcelain --untracked-files=no)" ]] ||
	die "the tracked files must have no uncommitted changes; the bump starts from a clean tree"

# git can only restore what it tracks, and a copy into a symlink would change another file.
for file in "${FILES[@]}"; do
	if [[ ! -f "${file}" || -L "${file}" ]] || ! git ls-files --error-unmatch -- "${file}" >/dev/null 2>&1; then
		die "${file} must be a regular file that git tracks"
	fi
done

# Whether $1 > $2 as versions (both strict X.Y.Z).
newer() { [[ "$1" != "$2" && "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n1)" == "$1" ]]; }

# The released versions: the `vX.Y.Z` tags, and the legacy tags without `v`.
mapfile -t V_TAGS < <(git tag --list | sed -n 's/^v//p' | { grep -E "${STRICT}" || true; } | sort -V)
mapfile -t LEGACY_TAGS < <(git tag --list | { grep -E "${STRICT}" || true; } | sort -V)
HIGHEST="$(printf '%s\n' "${LEGACY_FLOOR}" "${V_TAGS[@]}" "${LEGACY_TAGS[@]}" | sort -V | tail -n1)"
newer "${VERSION}" "${HIGHEST}" || die "${VERSION} is not higher than the highest release, ${HIGHEST}"
LAST_TAG=""
if [[ "${#V_TAGS[@]}" -gt 0 ]]; then
	LAST_TAG="v${V_TAGS[-1]}"
fi
released() { grep -qxF -- "$1" < <(printf '%s\n' "${V_TAGS[@]}" "${LEGACY_TAGS[@]}"); }
# Whether $1 is a release of the application this one replaces.
legacy() { [[ -n "${LEGACY_FLOOR}" ]] && ! newer "$1" "${LEGACY_FLOOR}"; }

# The [package] table runs from its header to the next table header; exactly one
# `version = "..."` line in it is rewritten.
tmp_dir="$(mktemp -d)"
read -r count current < <(awk -v version="${VERSION}" '
	/^\[/ { in_table = ($0 == "[package]") }
	in_table && /^version = "[^"]*"$/ { old = $0; $0 = "version = \"" version "\""; n++ }
	{ print > out }
	END { gsub(/^version = "|"$/, "", old); print n + 0, (old == "" ? "-" : old) }
' out="${tmp_dir}/Cargo.toml" "${CARGO_MANIFEST}")
[[ "${count}" == 1 ]] || die "[package] in ${CARGO_MANIFEST} has ${count} version lines, expected 1"
[[ "${current}" =~ ${STRICT} ]] || die "${CARGO_MANIFEST} carries '${current}', not X.Y.Z"
newer "${VERSION}" "${current}" || die "${VERSION} is not higher than the version ${CARGO_MANIFEST} carries, ${current}"

# The project() call opens meson.build and ends at the first `)` alone on a line; its one
# `version: '...'` keyword line is rewritten.
read -r count < <(awk -v version="${VERSION}" '
	/^project\(/ { in_call = 1 }
	in_call && /^    version: '\''[^'\'']*'\'',$/ { $0 = "    version: '\''" version "'\'',"; n++ }
	in_call && /^\)$/ { in_call = 0 }
	{ print > out }
	END { print n + 0 }
' out="${tmp_dir}/meson.build" "${MESON_BUILD}")
[[ "${count}" == 1 ]] || die "the project() call of ${MESON_BUILD} has ${count} version lines, expected 1"

# The text of an <li>, escaped for XML.
xml_escape() { sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's/"/\&quot;/g'; }

# The first stable release: no `v` tag of major 1 or higher yet.
first_stable() {
	[[ "${VERSION%%.*}" -ge 1 ]] || return 1
	local version
	for version in "${V_TAGS[@]}"; do
		[[ "${version%%.*}" -eq 0 ]] || return 1
	done
}
NOTES_FILE=""
if first_stable && [[ -f "${NOTES_DIR}/first-stable.txt" ]]; then
	NOTES_FILE="${NOTES_DIR}/first-stable.txt"
elif [[ -z "${LAST_TAG}" && -f "${NOTES_DIR}/first.txt" ]]; then
	NOTES_FILE="${NOTES_DIR}/first.txt"
fi
if [[ -n "${NOTES_FILE}" ]]; then
	mapfile -t ITEMS < <(sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' -e '/^$/d' "${NOTES_FILE}")
	[[ "${#ITEMS[@]}" -gt 0 ]] || die "${NOTES_FILE} holds no text"
elif [[ -z "${LAST_TAG}" ]]; then
	ITEMS=("Initial release")
else
	# Oldest first. A subject's type, scope and `!` go; its first letter is capitalised.
	mapfile -t ITEMS < <(git log --no-merges --reverse --format=%s "${LAST_TAG}..HEAD" |
		sed -nE 's/^(feat|fix)(\([^)]*\))?!?: +(.+)$/\3/p' |
		awk '{ print toupper(substr($0, 1, 1)) substr($0, 2) }')
	# Then the `Release-Note:` trailers of the same commits, oldest first, each as written: a note
	# a release needs beyond its subjects. A commit without the trailer prints an empty line, which is
	# dropped.
	mapfile -t NOTES < <(git log --no-merges --reverse \
		--format='%(trailers:key=Release-Note,valueonly,unfold)' "${LAST_TAG}..HEAD" |
		sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' -e '/^$/d')
	ITEMS+=("${NOTES[@]}")
	if [[ "${#ITEMS[@]}" -eq 0 ]]; then
		ITEMS=("Maintenance release")
	fi
fi
if [[ -n "${SOURCE_DATE_EPOCH:-}" ]]; then
	DATE="$(date -u -d "@${SOURCE_DATE_EPOCH}" +%Y-%m-%d)"
else
	DATE="$(date -u +%Y-%m-%d)"
fi
{
	printf '    <release version="%s" date="%s">\n' "${VERSION}" "${DATE}"
	printf '      <description translate="no">\n'
	printf '        <ul>\n'
	for item in "${ITEMS[@]}"; do
		printf '          <li>%s</li>\n' "$(xml_escape <<<"${item}")"
	done
	printf '        </ul>\n'
	printf '      </description>\n'
	printf '    </release>\n'
} >"${tmp_dir}/entry.xml"

# The <releases> list with the new entry on top and the unpublished entries gone.
# An entry runs from its `<release version="...">` line to its `</release>` line (or is one
# self-closing line).
mapfile -t DROPPED < <(sed -nE 's/^    <release version="([^"]+)".*/\1/p' "${METAINFO}" | while read -r version; do
	if [[ "${version}" == "${VERSION}" ]]; then
		echo "!${version}"
	elif ! legacy "${version}" && ! released "${version}"; then
		echo "${version}"
	fi
done)
for version in "${DROPPED[@]}"; do
	[[ "${version}" != "!"* ]] || die "${METAINFO} already has a <release> for ${version#!}"
done
read -r count < <(awk -v entry="${tmp_dir}/entry.xml" -v dropped="${DROPPED[*]}" '
	BEGIN { split(dropped, list, " "); for (i in list) drop[list[i]] = 1 }
	skipping {
		if ($0 ~ /^    <\/release>$/) skipping = 0
		next
	}
	match($0, /^    <release version="[^"]+"/) {
		version = substr($0, 23, RLENGTH - 23)
		if (version in drop) {
			if ($0 !~ /\/>$/) skipping = 1
			next
		}
	}
	{ print > out }
	$0 == "  <releases>" {
		while ((getline line < entry) > 0) print line > out
		n++
	}
	END { print n + 0 }
' out="${tmp_dir}/metainfo" "${METAINFO}")
[[ "${count}" == 1 ]] || die "${METAINFO} has ${count} '  <releases>' lines, expected 1"

WRITTEN=1
cp "${tmp_dir}/Cargo.toml" "${CARGO_MANIFEST}"
cp "${tmp_dir}/meson.build" "${MESON_BUILD}"
cp "${tmp_dir}/metainfo" "${METAINFO}"

# A plain resolve rewrites the root package's entry of Cargo.lock and nothing else; `cargo update`
# could also move dependencies. It needs the registry index, which the workflow's bump job fetches.
"${CARGO}" metadata --format-version 1 >/dev/null || die "cargo could not resolve the workspace"
"${CARGO}" metadata --format-version 1 --locked >/dev/null || die "Cargo.lock is not up to date after the resolve"

changed="$(git diff --name-only | sort)"
[[ "${changed}" == "$(printf '%s\n' "${FILES[@]}" | sort)" ]] ||
	die "expected ${FILES[*]} to change, got: ${changed//$'\n'/, }"
lock_change="$(git diff --no-ext-diff -U0 -- "${CARGO_LOCK}" | sed -nE '/^(---|\+\+\+) /d; /^[-+]/p')"
[[ "${lock_change}" == "-version = \"${current}\""$'\n'"+version = \"${VERSION}\"" ]] ||
	die "the resolve changed more than the root package's version in ${CARGO_LOCK}: ${lock_change//$'\n'/ }"
# That one entry is the root package's: the second, --locked, resolve proved the lock matches the
# manifests, and only the root manifest changed.

if [[ "${#DROPPED[@]}" -gt 0 ]]; then
	echo "release-bump: removed the unpublished <release> entries ${DROPPED[*]}"
fi
git diff --stat
echo "release-bump: ${MODULE} is at ${VERSION}"
