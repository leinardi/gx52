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
# The version policy of an application's release, checked on the raw version input of its Release
# workflow before any version is resolved. svu is not used before the first stable release: on a 0.x
# history it turns a breaking change into 1.0.0. So, while no vX.Y.Z tag is 1.0.0 or higher:
#
#   - an empty input fails ("give the version explicitly before 1.0.0");
#   - an explicit version must be in the PRE_STABLE range of build-aux/release.conf, or its
#     FIRST_STABLE (scripts/release-conf.sh).
#
# From the first v1.0.0 (or higher) tag on, an empty input is allowed (svu derives the version) and
# an explicit one is left to the resolver, which requires it higher than every release.
#
# Usage: scripts/release-policy.sh [VERSION]   (X.Y.Z or vX.Y.Z; empty or absent: derive)
#
# It reads the tags of the repository it runs in, so the checkout needs them (fetch-tags).

set -euo pipefail

die() {
	echo "release-policy: $*" >&2
	exit 1
}

SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/release-conf.sh
source "${SCRIPTS}/release-conf.sh"
load_release_conf "${SCRIPTS}/.."

[[ $# -le 1 ]] || die "usage: release-policy.sh [VERSION]"
INPUT="${1:-}"
STRICT='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'

VERSION="${INPUT#v}"
if [[ -n "${INPUT}" && ! "${VERSION}" =~ ${STRICT} ]]; then
	die "the version must be X.Y.Z or vX.Y.Z with no leading zeros, no pre-release and no build metadata (got '${INPUT}')"
fi

while read -r tag; do
	tag="${tag#v}"
	if [[ "${tag}" =~ ${STRICT} && "${tag%%.*}" -ge 1 ]]; then
		echo "release-policy: v${tag} is released: ${VERSION:-the version svu derives} is allowed"
		exit 0
	fi
done < <(git tag --list 'v*')

[[ -n "${INPUT}" ]] || die "give the version explicitly before 1.0.0"
if [[ "${VERSION}" == "${PRE_STABLE}".* || "${VERSION}" == "${FIRST_STABLE}" ||
	("${FIRST_STABLE}" == *.x && "${VERSION}" == "${FIRST_STABLE%x}"*) ]]; then
	echo "release-policy: ${VERSION} is allowed"
	exit 0
fi
pre_stable="${PRE_STABLE}.x"
[[ "${PRE_STABLE}" != 0 ]] || pre_stable=0.x.y
die "before the first stable release the version must be ${pre_stable} or ${FIRST_STABLE} (got '${VERSION}')"
