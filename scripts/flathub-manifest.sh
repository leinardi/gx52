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
# Writes the payload of the Flathub repository from the stable manifest of a tagged tree
# (build-aux/APP_ID.json). The release attaches it as flathub-payload.tar, and every Flathub pull
# request (scripts/flathub-release.sh) carries it. A tagged git source of the application does not
# supply the manifest's local files, so the payload holds them all, at their paths relative to the
# manifest. APP_ID, MODULE and REPOSITORY are those of build-aux/release.conf:
#
#   - the manifest, in which only the app's own source changes: the one `dir` source of the MODULE
#     module becomes
#
#       {"type": "git", "url": "https://github.com/REPOSITORY.git", "tag": TAG, "commit": COMMIT,
#        "disable-submodules": true}
#
#     in the same place (a submodule is not part of the payload); everything else (the
#     cargo-sources.json entry, the inline .cargo/config.toml that vendors the crates, the runtime,
#     the SDK extensions, the finish-args and the modules) is the tagged manifest's, unchanged;
#   - every file it refers to, and every file those refer to (cargo-sources.json, module files and
#     their patches), found by scripts/flathub-refs.jq.
#
# It fails unless the manifest has exactly one MODULE module with exactly one `dir` source, when that
# module already has a git source of the application's repository, when a
# `dir` source or another local source is left anywhere, when a referenced file is missing, and
# when a path a file names leads outside the payload (absolute, or above the manifest's directory) or
# is one flathub-release.sh would refuse: every file but the manifest and cargo-sources.json is under
# modules/ or patches/.
# The payload directory must not exist yet or be empty; nothing is left in it on a failure.
#
# Usage: scripts/flathub-manifest.sh MANIFEST TAG COMMIT PAYLOAD_DIR
# Writes the manifest indented with four spaces, as Flathub's manifests are, and lists the payload.

set -euo pipefail

die() {
	echo "flathub-manifest: $*" >&2
	exit 1
}

SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/release-conf.sh
source "${SCRIPTS}/release-conf.sh"
load_release_conf "${SCRIPTS}/.."

REPOSITORY_URL="https://github.com/${REPOSITORY}.git"
REFS="${SCRIPTS}/flathub-refs.jq"

[[ $# -eq 4 ]] || die "usage: flathub-manifest.sh MANIFEST TAG COMMIT PAYLOAD_DIR"
MANIFEST="$1"
TAG="$2"
COMMIT="$3"
PAYLOAD="$4"
[[ -f "${MANIFEST}" ]] || die "${MANIFEST} is not a file"
[[ "$(basename "${MANIFEST}")" == "${APP_ID}.json" ]] || die "the manifest is not called ${APP_ID}.json: ${MANIFEST}"
command -v jq >/dev/null || die "jq is not on PATH"
[[ "${TAG}" =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
	die "the tag must be vX.Y.Z (got '${TAG}')"
[[ "${COMMIT}" =~ ^[0-9a-f]{40}$ ]] || die "the commit must be a full 40-hex SHA (got '${COMMIT}')"
if [[ -e "${PAYLOAD}" ]]; then
	[[ -d "${PAYLOAD}" && -z "$(ls -A "${PAYLOAD}")" ]] || die "${PAYLOAD} exists and is not an empty directory"
fi

ROOT="$(cd "$(dirname "${MANIFEST}")" && pwd -P)"
PAYLOAD="$(realpath -m "${PAYLOAD}")"
NAME="$(basename "${MANIFEST}")"
SOURCE="$(jq -n --arg url "${REPOSITORY_URL}" --arg tag "${TAG}" --arg commit "${COMMIT}" \
	'{type: "git", url: $url, tag: $tag, commit: $commit, "disable-submodules": true}')"

# Written into a staging directory next to the payload, moved there only once complete.
mkdir -p "$(dirname "${PAYLOAD}")"
STAGE="$(mktemp -d "${PAYLOAD}.stage.XXXXXX")"
trap 'rm -rf "${STAGE}"' EXIT

# -e: an empty file gives no result, which jq alone calls a success.
jq -e --indent 4 --arg module "${MODULE}" --argjson source "${SOURCE}" '
	def is_dir: type == "object" and .type == "dir";
	if (.modules | type) != "array" then error("the manifest has no modules list") else . end
	| ([.modules[] | select(type == "object" and .name == $module)] | length) as $apps
	| if $apps != 1 then error("the manifest has \($apps) \($module) modules, expected 1") else . end
	| .modules |= map(
		if type == "object" and .name == $module then
			([.sources[]? | select(is_dir)] | length) as $dirs
			| if $dirs != 1 then error("the \($module) module has \($dirs) dir sources, expected 1") else . end
			| if any(.sources[]?; type == "object" and .type == "git"
				and ((.url // "") | rtrimstr("/") | rtrimstr(".git")) == ($source.url | rtrimstr(".git")))
				then error("the \($module) module already has a git source of \($source.url)") else . end
			| .sources |= map(if is_dir then $source else . end)
		else . end)
' "${MANIFEST}" >"${STAGE}/${NAME}" || die "could not migrate ${MANIFEST}"

# The files of the payload, relative to the manifest's directory: a queue of JSON files whose
# references are read in turn. A path is resolved against the directory of the file naming it.
# A file may be named both as it is and as JSON, so what is copied and what is read are kept apart.
declare -A SEEN=(["${NAME}"]=1) READ=(["${NAME}"]=1)
QUEUE=("${NAME}")
while ((${#QUEUE[@]} > 0)); do
	file="${QUEUE[0]}"
	QUEUE=("${QUEUE[@]:1}")
	# The migrated manifest is read from the stage, every other file from the tree.
	if [[ "${file}" == "${NAME}" ]]; then
		read_from="${STAGE}/${NAME}"
	else
		read_from="${ROOT}/${file}"
	fi
	# An empty file refers to nothing, and jq calls that a success.
	jq -e -s 'length == 1' "${read_from}" >/dev/null || die "${file} does not hold one JSON document"
	refs="$(jq -r -f "${REFS}" "${read_from}")" || die "${file} is not a JSON manifest or module file"
	while IFS=$'\t' read -r kind path; do
		[[ -n "${kind}" ]] || continue
		[[ "${kind}" != local ]] || die "${file} names the local source '${path}', which a payload cannot hold"
		[[ "${path}" != /* ]] || die "${file} names '${path}', outside the payload"
		dir="$(dirname "${file}")"
		# -s: the name the manifest uses, which the payload must have, not the one a symlink leads to.
		relative="$(realpath -m -s --relative-to="${ROOT}" "${ROOT}/${dir}/${path}")"
		[[ "${relative}" != .. && "${relative}" != ../* ]] ||
			die "${file} names '${path}', outside the payload"
		payload_file_allowed "${relative}" ||
			die "${file} names '${path}', which a payload cannot hold: its files are ${APP_ID}.json, cargo-sources.json and what is under modules/ and patches/, with no hidden or oddly named one"
		[[ -f "${ROOT}/${relative}" ]] || die "${file} names '${path}', which does not exist"
		[[ "$(realpath "${ROOT}/${relative}")" == "${ROOT}/${relative}" ]] ||
			die "${file} names '${path}', which is a symlink or behind one"
		if [[ -z "${SEEN[${relative}]:-}" ]]; then
			SEEN["${relative}"]=1
			mkdir -p "${STAGE}/$(dirname "${relative}")"
			cp "${ROOT}/${relative}" "${STAGE}/${relative}"
		fi
		if [[ "${kind}" == json && -z "${READ[${relative}]:-}" ]]; then
			READ["${relative}"]=1
			QUEUE+=("${relative}")
		fi
	done <<<"${refs}"
done

# No dir source may be left anywhere: the build would read a directory Flathub does not have.
if (($(jq '[.. | objects | select(.type? == "dir")] | length' "${STAGE}/${NAME}") > 0)); then
	die "a dir source is left outside the ${MODULE} module"
fi

# A rename, so a failure leaves no half-written payload that the next run would refuse.
chmod "$(printf '%o' $((0777 & ~$(umask))))" "${STAGE}"
[[ ! -d "${PAYLOAD}" ]] || rmdir "${PAYLOAD}"
mv -T "${STAGE}" "${PAYLOAD}"
echo "flathub-manifest: the payload of ${TAG} in ${PAYLOAD}:"
(cd "${PAYLOAD}" && find . -type f -printf '%P\n' | LC_ALL=C sort)
