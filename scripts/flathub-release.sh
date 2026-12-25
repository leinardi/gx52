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
# The maintainer's side of the Flathub repository of the application build-aux/release.conf names
# (scripts/release-conf.sh). It keeps a clone of flathub/APP_ID under FLATHUB_DIR, prepares a branch
# there, pushes it with the maintainer's own git login and opens its pull request with the
# maintainer's gh login (or updates the one already open). It never pushes to `master`, and pushes
# `beta` only to create it.
#
# It serves the releases after the first submission to flathub/flathub, which is made by hand and
# creates the repository. While build-aux/flathub/first-submission is committed, `pr` refuses to run.
#
#   pr VERSION BASE    a branch MODULE/vVERSION-BASE from BASE (master, or beta once the repository
#                      has one) of one commit whose tree is the release vVERSION: the files of its
#                      flathub-payload.tar asset, build-aux/flathub/flathub.json, the README
#                      (build-aux/flathub/README.md, or BASE's own without one), BASE's own .github
#                      (its issue templates, say) and nothing else. The pull request's body ends with
#                      build-aux/flathub/permissions.md, if there is one. Against master a 0.x
#                      release is only ever the test build a new beta branch is created from, and is
#                      never merged.
#   beta VERSION       creates `beta` from the open pull request of VERSION into master, once its
#                      test build passed, and closes that pull request. The commit pushed is the one
#                      the build passed on: with no pull request, a missing, failed or skipped build,
#                      or a branch that moved, nothing is pushed. When beta was created and only the
#                      closing failed, running it again closes the pull request and pushes nothing.
#   merge BASE         waits for the open MODULE/* pull request into BASE to pass Flathub's test
#                      build (the BUILD_CHECK check, on its head commit, with no other check
#                      failing), prints the test build's install command, and merges that commit on
#                      confirmation (ASSUME_YES=1 answers yes, ASSUME_YES=0 no). The pull request of a
#                      0.x release into master is refused.
#
# The payload is downloaded from the release and checked before anything is extracted or pushed:
# its entries are regular files and directories only (no link, no device), with relative paths
# whose components never start with a dot (no .., no .git), each listed once; its files are
# APP_ID.json and cargo-sources.json at the top and files under modules/ and patches/, and exactly
# the files the manifest refers to (scripts/flathub-refs.jq), whatever it names; and the manifest
# names the tag and the commit the tag points at. It is extracted into a fresh temporary directory,
# never into the clone, and the tree there is checked again before it is copied. Re-running `pr`
# rebuilds its branch from the base and force-pushes it (with a lease), so it also refreshes an open
# pull request.
#
# Usage: scripts/flathub-release.sh pr VERSION BASE | beta VERSION | merge BASE
#
# Environment: FLATHUB_DIR (the directory holding the Flathub clone, required), FLATHUB_URL (what
# it clones and pushes to, default the SSH URL of the Flathub repository; an existing clone of the
# same repository under another URL is switched to it), and for the tests UPSTREAM_URL and
# RELEASES_URL (default: the GitHub repository and its release downloads), GH (default: gh),
# POLL_SECONDS (default 30), WAIT_SECONDS (how long beta and merge wait for the test build, default
# 7200) and BUILD_CHECK (the check of Flathub's test build, default flathub/build).

set -euo pipefail
# The checks parse tar's verbose listing and sort paths: one locale for both.
export LC_ALL=C

die() {
	echo "flathub-release: $*" >&2
	exit 1
}

SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/release-conf.sh
source "${SCRIPTS}/release-conf.sh"
load_release_conf "${SCRIPTS}/.."

FLATHUB_REPO="flathub/${APP_ID}"
FLATHUB_URL="${FLATHUB_URL:-git@github.com:${FLATHUB_REPO}.git}"
UPSTREAM_URL="${UPSTREAM_URL:-https://github.com/${REPOSITORY}.git}"
RELEASE_PAGES="https://github.com/${REPOSITORY}/releases"
RELEASES_URL="${RELEASES_URL:-${RELEASE_PAGES}}"
GH="${GH:-gh}"
POLL_SECONDS="${POLL_SECONDS:-30}"
WAIT_SECONDS="${WAIT_SECONDS:-7200}"
BUILD_CHECK="${BUILD_CHECK:-flathub/build}"
FILES_DIR="${SCRIPTS}/../build-aux/flathub"
# Committed while the Flathub repository does not exist yet (its content says why).
FIRST_SUBMISSION="${FILES_DIR}/first-submission"
REFS="${SCRIPTS}/flathub-refs.jq"
PAYLOAD_ASSET=flathub-payload.tar
# jq's own $module, not the shell's.
# shellcheck disable=SC2016
APP_SOURCE='.modules[] | select(type == "object" and .name == $module) | .sources[]
	| select(type == "object" and .type == "git" and .url == $url)'

usage() {
	die "usage: flathub-release.sh pr VERSION BASE | beta VERSION | merge BASE"
}

check_version() {
	[[ "$1" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
		die "the version must be X.Y.Z (got '$1')"
}

# OWNER/NAME of a GitHub URL in its HTTPS, SSH or scp-like form, or the URL itself for anything
# else (a local path), so the two spellings of one repository compare equal.
github_repository() {
	local url="${1%.git}"
	url="${url#https://github.com/}"
	url="${url#ssh://git@github.com/}"
	url="${url#git@github.com:}"
	echo "${url}"
}

# The clone, fetched and clean, in the working directory.
open_clone() {
	[[ -n "${FLATHUB_DIR:-}" ]] || die "FLATHUB_DIR is not set"
	local clone="${FLATHUB_DIR}/${APP_ID}"
	if [[ ! -d "${clone}/.git" ]]; then
		mkdir -p "${FLATHUB_DIR}"
		git clone --quiet "${FLATHUB_URL}" "${clone}"
	fi
	cd "${clone}"
	local origin
	origin="$(git config --get remote.origin.url)"
	if [[ "${origin}" != "${FLATHUB_URL}" ]]; then
		[[ "$(github_repository "${origin}")" == "$(github_repository "${FLATHUB_URL}")" ]] ||
			die "${clone} is a clone of ${origin}, not ${FLATHUB_URL}"
		git remote set-url origin "${FLATHUB_URL}"
		echo "${clone}: origin is now ${FLATHUB_URL} (was ${origin})."
	fi
	[[ -z "$(git status --porcelain)" ]] || die "${clone} has uncommitted changes"
	git fetch --quiet --prune origin
}

has_branch() {
	git show-ref --verify --quiet "refs/remotes/origin/$1"
}

# The commit tag $1 names on the upstream repository (the peeled one for an annotated tag).
tag_commit() {
	local refs
	refs="$(git ls-remote "${UPSTREAM_URL}" "refs/tags/$1" "refs/tags/$1^{}")"
	[[ -n "${refs}" ]] || die "the tag $1 does not exist on ${UPSTREAM_URL}"
	awk -v peeled="refs/tags/$1^{}" '
		$2 == peeled { found = $1 } { last = $1 } END { print (found != "" ? found : last) }' <<<"${refs}"
}

# Downloads asset $2 of release $1 into directory $3.
download() {
	curl -fsSL --retry 3 -o "$3/$2" "${RELEASES_URL}/download/$1/$2" ||
		die "could not download $2 of the release $1"
}

# Rebuilds branch $1 from origin/$2, lets the caller change the tree, commits it with message $3,
# and pushes it. Exits 0 with a note when the tree equals the base's.
commit_and_push() {
	local branch="$1" base="$2" message="$3"
	git add --all
	if git diff --cached --quiet "origin/${base}"; then
		echo "Nothing to change: ${base} already has this tree."
		git switch --quiet --detach "origin/${base}"
		git branch --quiet -D "${branch}"
		exit 0
	fi
	git commit --quiet --no-verify -m "${message}"
	git --no-pager show --stat --format='%s' HEAD
	git push --quiet --force-with-lease origin "HEAD:refs/heads/${branch}"
}

# The URL of the open pull request of branch $1 into $2, empty when there is none. Like `merge`, it
# skips one from a fork, whose branch may have any name.
open_pull_request() {
	"${GH}" pr list --repo "${FLATHUB_REPO}" --head "$1" --base "$2" --state open \
		--json url,isCrossRepository --jq '[.[] | select(.isCrossRepository | not)][0].url // empty'
}

# Opens the pull request of branch $1 into $2 with title $3 and body $4, or updates the open one.
publish_pull_request() {
	local url
	url="$(open_pull_request "$1" "$2")"
	if [[ -n "${url}" ]]; then
		"${GH}" pr edit "${url}" --repo "${FLATHUB_REPO}" --title "$3" --body "$4" >/dev/null
		echo
		echo "Updated the pull request: ${url}"
	else
		url="$("${GH}" pr create --repo "${FLATHUB_REPO}" --base "$2" --head "$1" --title "$3" --body "$4")"
		echo
		echo "Opened the pull request: ${url}"
	fi
}

pr() {
	local version="$1" base="$2"
	check_version "${version}"
	check_base "${base}"
	[[ ! -e "${FIRST_SUBMISSION}" ]] ||
		die "build-aux/flathub/first-submission is committed: ${FLATHUB_REPO} does not exist before the first submission, which is made by hand; delete the marker once it exists"
	[[ -f "${FILES_DIR}/flathub.json" ]] || die "build-aux/flathub/flathub.json does not exist"
	local tag="v${version}" branch="${MODULE}/v${version}-${base}"
	local commit
	commit="$(tag_commit "${tag}")"

	# Fetched, checked and extracted before the clone is touched, so a refused release leaves it as
	# it was.
	ASSETS="$(mktemp -d)"
	trap 'rm -rf "${ASSETS}"' EXIT
	download "${tag}" "${PAYLOAD_ASSET}" "${ASSETS}"
	check_payload "${ASSETS}/${PAYLOAD_ASSET}" "${tag}" "${commit}"
	local files
	files="$(payload_files "${ASSETS}/${PAYLOAD_ASSET}")"
	mkdir "${ASSETS}/payload"
	tar --extract --no-same-owner --no-same-permissions --file="${ASSETS}/${PAYLOAD_ASSET}" \
		--directory="${ASSETS}/payload" || die "could not extract the release's ${PAYLOAD_ASSET}"
	[[ -z "$(find "${ASSETS}/payload" -mindepth 1 ! -type f ! -type d -print -quit)" ]] ||
		die "the extracted payload holds something other than files and directories"
	[[ "$(cd "${ASSETS}/payload" && find . -type f -printf '%P\n' | LC_ALL=C sort)" == "${files}" ]] ||
		die "the extracted payload is not the files its listing named"

	open_clone
	has_branch "${base}" ||
		die "${FLATHUB_REPO} has no ${base} branch yet: run 'pr ${version} master' and 'beta ${version}' to create it"
	local test_build=""
	if [[ "${base}" == master && "${version}" == 0.* ]]; then
		! has_branch beta || die "${tag} is a 0.x release, and ${FLATHUB_REPO} has a beta branch: run 'pr ${version} beta'"
		test_build=1
	fi

	git switch --quiet --force-create "${branch}" "origin/${base}"
	# Everything else goes: the tree is the payload, flathub.json, the README and the base's .github,
	# which the payload cannot hold (no path component starts with a dot).
	git rm -r --quiet --ignore-unmatch -- .
	cp -R "${ASSETS}/payload/." .
	cp "${FILES_DIR}/flathub.json" flathub.json
	if [[ -f "${FILES_DIR}/README.md" ]]; then
		cp "${FILES_DIR}/README.md" README.md
	elif git cat-file -e "origin/${base}:README.md" 2>/dev/null; then
		git checkout --quiet "origin/${base}" -- README.md
	fi
	if git cat-file -e "origin/${base}:.github" 2>/dev/null; then
		git checkout --quiet "origin/${base}" -- .github
	fi

	local title="Update to ${tag}" body
	body="Release: ${RELEASE_PAGES}/tag/${tag}

The manifest and every file it refers to are the release's ${PAYLOAD_ASSET}; the other files come from build-aux/flathub in ${REPOSITORY}."
	if [[ -n "${test_build}" ]]; then
		title="${title}: test build for the beta branch"
		body="${body}

Test build for the new beta branch: not to be merged into master. Once the build passes, beta is created at this pull request's commit, and the pull request is closed."
	fi
	if [[ -f "${FILES_DIR}/permissions.md" ]]; then
		body="${body}

$(cat "${FILES_DIR}/permissions.md")"
	fi
	commit_and_push "${branch}" "${base}" "${title}"
	publish_pull_request "${branch}" "${base}" "${title}" "${body}"
	if [[ -n "${test_build}" ]]; then
		echo "Once its test build passes: make flathub-beta VERSION=${version}"
	elif [[ "${base}" == master ]] && ! has_branch beta; then
		echo "Once its test build passes: make flathub-merge FLATHUB_BASE=master, or, to start a beta" \
			"channel with this release instead: make flathub-beta VERSION=${version}"
	fi
}

# The regular files of payload $1, one a line, sorted, from its listing (nothing is extracted).
payload_files() {
	tar --list --verbose --numeric-owner --file="$1" |
		awk 'substr($1, 1, 1) == "-" { print $6 }' | LC_ALL=C sort
}

# Checks payload $1 of tag $2 at commit $3 from its listing and the files read out of it, before
# anything is extracted.
check_payload() {
	local tar="$1" tag="$2" commit="$3" listing
	listing="$(tar --list --verbose --numeric-owner --file="${tar}")" ||
		die "the release's ${PAYLOAD_ASSET} is not a tar archive"
	[[ -n "${listing}" ]] || die "the release's ${PAYLOAD_ASSET} is empty"
	local line type name
	while IFS= read -r line; do
		type="${line:0:1}"
		# Mode, owner, size, date, time, name: a name with a blank, or a link's "-> target", has more.
		name="$(awk 'NF == 6 { print $6 }' <<<"${line}")"
		[[ "${type}" == - || "${type}" == d ]] ||
			die "${PAYLOAD_ASSET} holds an entry that is not a regular file or a directory: ${line}"
		[[ -n "${name}" && "${name}" =~ ${PAYLOAD_PATH} ]] ||
			die "${PAYLOAD_ASSET} holds a path that is not allowed: ${line}"
		name="${name%/}"
		if [[ "${type}" == d ]]; then
			[[ "${name}" == modules || "${name}" == patches || "${name}" == modules/* || "${name}" == patches/* ]] ||
				die "${PAYLOAD_ASSET} holds a directory outside modules/ and patches/: ${name}"
		else
			payload_file_allowed "${name}" ||
				die "${PAYLOAD_ASSET} holds a file outside the manifest, cargo-sources.json, modules/ and patches/: ${name}"
		fi
	done <<<"${listing}"
	local duplicates
	duplicates="$(awk '{ name = $6; sub(/\/$/, "", name); print name }' <<<"${listing}" | LC_ALL=C sort | uniq -d)"
	[[ -z "${duplicates}" ]] || die "${PAYLOAD_ASSET} lists an entry more than once: ${duplicates//$'\n'/, }"

	local files
	files="$(payload_files "${tar}")"
	grep -qxF "${APP_ID}.json" <<<"${files}" || die "${PAYLOAD_ASSET} has no ${APP_ID}.json"
	tar --extract --to-stdout --file="${tar}" "${APP_ID}.json" |
		jq -e --arg tag "${tag}" --arg commit "${commit}" \
			--arg module "${MODULE}" --arg url "https://github.com/${REPOSITORY}.git" "[${APP_SOURCE}] | length == 1 and .[0].tag == \$tag and .[0].commit == \$commit" >/dev/null ||
		die "the release's ${APP_ID}.json does not name ${tag} at ${commit}"

	# The files the manifest refers to, read out of the archive one by one (to stdout, never to
	# disk), resolved against the directory of the file naming them.
	# A file may be named both as it is and as JSON: what the archive must hold and what is read are
	# kept apart.
	local -A wanted=(["${APP_ID}.json"]=1) read=(["${APP_ID}.json"]=1)
	local queue=("${APP_ID}.json") file refs kind path relative
	while ((${#queue[@]} > 0)); do
		file="${queue[0]}"
		queue=("${queue[@]:1}")
		grep -qxF "${file}" <<<"${files}" || die "${PAYLOAD_ASSET} has no ${file}, which the manifest refers to"
		# An empty file refers to nothing, and jq calls that a success.
		tar --extract --to-stdout --file="${tar}" "${file}" | jq -e -s 'length == 1' >/dev/null ||
			die "${file} in ${PAYLOAD_ASSET} does not hold one JSON document"
		refs="$(tar --extract --to-stdout --file="${tar}" "${file}" | jq -r -f "${REFS}")" ||
			die "${file} in ${PAYLOAD_ASSET} is not a JSON manifest or module file"
		while IFS=$'\t' read -r kind path; do
			[[ -n "${kind}" ]] || continue
			[[ "${kind}" != local ]] || die "${file} names the local source '${path}'"
			[[ "${path}" != /* ]] || die "${file} names '${path}', outside the payload"
			relative="$(realpath -m --relative-to=/payload "/payload/$(dirname "${file}")/${path}")"
			[[ "${relative}" != .. && "${relative}" != ../* ]] || die "${file} names '${path}', outside the payload"
			wanted["${relative}"]=1
			if [[ "${kind}" == json ]]; then
				[[ -z "${read[${relative}]:-}" ]] || continue
				read["${relative}"]=1
				queue+=("${relative}")
			else
				grep -qxF "${relative}" <<<"${files}" || die "${PAYLOAD_ASSET} has no ${relative}, which ${file} refers to"
			fi
		done <<<"${refs}"
	done
	local expected
	expected="$(printf '%s\n' "${!wanted[@]}" | LC_ALL=C sort)"
	[[ "${files}" == "${expected}" ]] || die "${PAYLOAD_ASSET} does not hold exactly the files the manifest refers to:
$(diff <(echo "${expected}") <(echo "${files}") || true)"
}

check_base() {
	[[ "$1" == beta || "$1" == master ]] || die "the base must be beta or master (got '$1')"
}

# Asks $1; yes only on an explicit y. ASSUME_YES=1 answers yes and ASSUME_YES=0 no, unasked.
confirm() {
	if [[ "${ASSUME_YES:-}" == 1 ]]; then
		echo "$1 [y/N] y (ASSUME_YES)"
		return 0
	fi
	if [[ "${ASSUME_YES:-}" == 0 ]]; then
		echo "$1 [y/N] n (ASSUME_YES)"
		return 1
	fi
	local answer=""
	if ! { exec 3</dev/tty; } 2>/dev/null; then
		echo "$1 [y/N] n (no terminal)"
		return 1
	fi
	read -r -u 3 -p "$1 [y/N] " answer || true
	exec 3<&-
	[[ "${answer}" == [yY] || "${answer}" == [yY][eE][sS] ]]
}

# The head commit of pull request $1.
head_commit() {
	local commit
	commit="$("${GH}" pr view "$1" --repo "${FLATHUB_REPO}" --json headRefOid --jq .headRefOid)"
	[[ "${commit}" =~ ^[0-9a-f]{40}$ ]] || die "could not read the head commit of $1 (got '${commit}')"
	echo "${commit}"
}

# Dies unless the head of pull request $1 is commit $2, the tip of branch $3.
check_head() {
	[[ "$(head_commit "$1")" == "$2" ]] || die "$1 is not at ${2:0:12}, the tip of $3: run this again"
}

# Waits until Flathub's test build of pull request $1 passed at commit $2, its head, and prints its
# checks and the test build's install command. Dies when a check failed, the build was skipped or is
# still missing after WAIT_SECONDS, or the head is another commit by then.
await_build() {
	local url="$1" commit="$2"
	# Flathub's bot reports on the head commit; other checks (flathub/permissions) can pass before
	# the build has started, so the build's own check must be there and have passed. Any failed
	# check stops it, and a skipped build is no build.
	local checks failed build waited=0
	while :; do
		checks="$("${GH}" pr checks "${url}" --repo "${FLATHUB_REPO}" --json name,bucket \
			--jq '.[] | "\(.bucket) \(.name)"' 2>/dev/null || true)"
		failed="$(grep -E '^(fail|cancel) ' <<<"${checks}" || true)"
		[[ -z "${failed}" ]] || die "the checks of ${url} failed:
${failed}"
		build="$(awk -v name="${BUILD_CHECK}" '$2 == name { print $1 }' <<<"${checks}")"
		[[ "${build}" != skipping ]] || die "${BUILD_CHECK} was skipped on ${url}: there is no test build"
		[[ "${build}" != pass ]] || break
		((waited < WAIT_SECONDS)) || die "${BUILD_CHECK} has not passed on ${url} after ${WAIT_SECONDS} seconds"
		((waited == 0)) && echo "Waiting for ${BUILD_CHECK} on ${url} (Flathub's test build)."
		sleep "${POLL_SECONDS}"
		waited=$((waited + POLL_SECONDS))
	done
	echo "The test build of ${url} passed, at ${commit:0:12}:"
	local head
	head="$(head_commit "${url}")"
	[[ "${head}" == "${commit}" ]] ||
		die "${url} moved from ${commit:0:12} to ${head:0:12} while its test build was checked: run this again"
	local line
	while read -r line; do
		echo "  ${line}"
	done <<<"${checks}"
	# Only the link of Flathub's bot for this application: anyone may comment on the pull request.
	local ref
	ref="$("${GH}" pr view "${url}" --repo "${FLATHUB_REPO}" --json comments \
		--jq '.comments[] | select(.author.login == "flathubbot") | .body' |
		grep -oE "https://dl\.flathub\.org/build-repo/[0-9]+/${APP_ID//./\\.}\.flatpakref" | tail -n 1 || true)"
	if [[ -n "${ref}" ]]; then
		echo "Try the test build: flatpak install --user ${ref}"
	fi
}

# Closes pull request $1, the test build beta was created from at commit $2. $3 is the version.
close_test_build() {
	"${GH}" pr close "$1" --repo "${FLATHUB_REPO}" \
		--comment "beta was created from this branch at $2; this pull request is not merged into master." ||
		die "beta exists, but $1 could not be closed: run 'beta $3' again to close it"
	echo "Closed the pull request into master: $1"
}

beta() {
	local version="$1"
	check_version "${version}"
	local source="${MODULE}/v${version}-master" url commit
	open_clone
	if has_branch beta; then
		# An earlier run may have created beta and failed to close the pull request. Only a commit beta
		# holds proves that: a branch rebuilt since is a pull request of its own.
		url="" commit=""
		if has_branch "${source}"; then
			commit="$(git rev-parse "origin/${source}")"
		fi
		if [[ -n "${commit}" ]] && git merge-base --is-ancestor "${commit}" origin/beta; then
			url="$(open_pull_request "${source}" master)"
		fi
		[[ -n "${url}" ]] || die "${FLATHUB_REPO} already has a beta branch: update it with 'pr ${version} beta'"
		check_head "${url}" "${commit}" "${source}"
		echo "beta was already created at ${commit:0:12}: only its pull request is left to close."
		close_test_build "${url}" "${commit}" "${version}"
		return
	fi
	has_branch "${source}" || die "no ${source} branch: run 'pr ${version} master' first"
	git merge-base --is-ancestor origin/master "origin/${source}" ||
		die "${source} is not based on the current master: run 'pr ${version} master' again"
	url="$(open_pull_request "${source}" master)"
	[[ -n "${url}" ]] || die "${source} has no open pull request into master, so no test build: run 'pr ${version} master' again"
	commit="$(git rev-parse "origin/${source}")"
	check_head "${url}" "${commit}" "${source}"
	await_build "${url}" "${commit}"
	# Exactly the commit that was built, and only while there is still no beta branch.
	git push --quiet --force-with-lease=refs/heads/beta: origin "${commit}:refs/heads/beta"
	echo "Created beta at ${commit:0:12}: its official build starts now."
	close_test_build "${url}" "${commit}" "${version}"
}

merge() {
	local base="$1"
	check_base "${base}"
	local found
	found="$("${GH}" pr list --repo "${FLATHUB_REPO}" --base "${base}" --state open \
		--json url,headRefName,isCrossRepository \
		--jq '.[] | select((.isCrossRepository | not) and (.headRefName | startswith("'"${MODULE}"'/"))) | "\(.url) \(.headRefName)"')"
	[[ -n "${found}" ]] || die "no open ${MODULE}/* pull request into ${base}: run make release or make flathub-pr first"
	[[ "$(wc -l <<<"${found}")" -eq 1 ]] || die "more than one open ${MODULE}/* pull request into ${base}:
${found}"
	local url head
	read -r url head <<<"${found}"
	[[ ! "${head}" =~ ^${MODULE}/v0\..*-master$ ]] ||
		die "${url} is the test build of the beta branch: create beta with make flathub-beta instead"

	# The merge is pinned to the commit the build passed on: a push to the branch meanwhile makes it
	# fail instead of merging a commit nobody saw built.
	local commit
	commit="$(head_commit "${url}")"
	await_build "${url}" "${commit}"
	confirm "Merge ${url} into ${base}, publishing it on Flathub?" ||
		die "not merged: run make flathub-merge again to merge it"
	"${GH}" pr merge "${url}" --repo "${FLATHUB_REPO}" --merge --match-head-commit "${commit}"
	echo "Merged: Flathub's official build of ${base} starts now, and publishes it within a few hours."
}

command -v jq >/dev/null || die "jq is not on PATH"
command -v curl >/dev/null || die "curl is not on PATH"
command -v tar >/dev/null || die "tar is not on PATH"
command -v "${GH}" >/dev/null || die "${GH} is not on PATH"
case "${1:-}" in
pr)
	[[ $# -eq 3 ]] || usage
	pr "$2" "$3"
	;;
beta)
	[[ $# -eq 2 ]] || usage
	beta "$2"
	;;
merge)
	[[ $# -eq 2 ]] || usage
	merge "$2"
	;;
*) usage ;;
esac
