#!/usr/bin/env bash
#
# MIT License
#
# Copyright (c) 2025 Roberto Leinardi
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

# No file names are expanded: the lists below hold names, split on blanks.
set -feuo pipefail

MK_REPO="${1:?MK repo (e.g. leinardi/make-common) required}"
VERSION="${2:?version (e.g. v1.2.0 or latest) required}"
MK_DIR="${3:?target .mk directory required}"
FILES="${4:?list of .mk files required}"
# Optional: scripts to fetch from scripts/ into this repository's scripts/, as plain file names.
SCRIPTS="${5:-}"

# Mode: normal bootstrap vs update
MK_UPDATE_MODE="${MK_COMMON_UPDATE:-0}"

# Resolve repo root (so Makefile can live anywhere in the repo)
REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"

SCRIPT_PATH="${REPO_ROOT}/scripts/bootstrap-mk-common.sh"

# Normalise MK_DIR and derive version file
MK_DIR="${MK_DIR%/}"
MK_VERSION_FILE="${MK_DIR}/.mk-common-version"
EXPECTED="${MK_REPO}@${VERSION}"

# A name with a path could install a file outside scripts/, and the bootstrap
# fetches itself already.
for f in ${SCRIPTS}; do
  if [[ ! "${f}" =~ ^[A-Za-z0-9_][A-Za-z0-9._-]*$ ]] || [[ "${f}" == "bootstrap-mk-common.sh" ]]; then
    echo "[mk] ERROR: MK_COMMON_SCRIPTS names plain files of scripts/, other than the bootstrap, not '${f}'" >&2
    exit 1
  fi
done

NEED_REFRESH=0
STORED_EXPECTED=""
STORED_SHA=""
STORED_SCRIPTS=""
REMOTE_SHA=""

# Resolves VERSION on the remote to a commit SHA: the tag, peeled when it is
# annotated (a raw download needs a commit, not a tag object), else a branch.
# Exact ref names only: a bare pattern would also match refs/tags/<x>/<version>.
resolve_sha() {
  git ls-remote "https://github.com/${MK_REPO}.git" \
    "refs/tags/${VERSION}" "refs/tags/${VERSION}^{}" "refs/heads/${VERSION}" 2>/dev/null \
    | awk -v tag="refs/tags/${VERSION}" -v head="refs/heads/${VERSION}" '
        $2 == tag "^{}" { peeled = $1 }
        $2 == tag       { tagged = $1 }
        $2 == head      { branch = $1 }
        END { print (peeled != "" ? peeled : (tagged != "" ? tagged : branch)) }'
}

# Whether a requested snippet or script is not here, or a script is here that no
# refresh fetched: the version file does not list it, so it is the repository's
# own file of that name. Asked in both modes: an older copy of this script
# ignores the list of scripts, so after it has updated itself the recorded SHA
# is current and the scripts are still to be fetched.
file_missing() {
  local f
  for f in ${FILES}; do
    [[ -f "${MK_DIR}/${f}" ]] || return 0
  done
  for f in ${SCRIPTS}; do
    [[ -f "${REPO_ROOT}/scripts/${f}" ]] || return 0
    [[ " ${STORED_SCRIPTS#scripts: } " == *" ${f} "* ]] || return 0
  done
  return 1
}

# Read existing version file, if any: "<repo>@<version> [sha]", and with scripts
# a second line, "scripts: <name>...", which an older copy of this script does
# not read.
if [[ -f "${MK_VERSION_FILE}" ]]; then
  {
    IFS=' ' read -r STORED_EXPECTED STORED_SHA || true
    IFS= read -r STORED_SCRIPTS || true
  } < "${MK_VERSION_FILE}"
fi

if [[ "${MK_UPDATE_MODE}" = "1" ]]; then
  # ---------------------------------------------------------------------------
  # UPDATE MODE: go online, compare remote SHA, refresh only if changed
  # ---------------------------------------------------------------------------
  REMOTE_SHA="$(resolve_sha)"

  if [[ -z "${REMOTE_SHA}" ]]; then
    echo "[mk] ERROR: could not resolve '${VERSION}' in https://github.com/${MK_REPO}.git" >&2
    echo "[mk]        Check MK_COMMON_VERSION or your network connection." >&2
    exit 1
  fi

  # Decide if we need to refresh:
  # - tag name changed
  # - or no stored SHA (first time / old format)
  # - or stored SHA != remote SHA (mutable tag/branch moved)
  # - or a requested file is missing
  if [[ "${STORED_EXPECTED}" != "${EXPECTED}" ]] \
     || [[ -z "${STORED_SHA}" ]] \
     || [[ "${STORED_SHA}" != "${REMOTE_SHA}" ]] \
     || file_missing; then
    NEED_REFRESH=1
  fi

  if [[ "${NEED_REFRESH}" -eq 0 ]]; then
    echo "[mk] Shared makefiles already up to date for ${EXPECTED} (${REMOTE_SHA})" >&2
    exit 0
  fi
else
  # ---------------------------------------------------------------------------
  # NORMAL MODE: only compare tag string + ensure files exist
  # ---------------------------------------------------------------------------
  if [[ -z "${STORED_EXPECTED}" ]] || [[ "${STORED_EXPECTED}" != "${EXPECTED}" ]]; then
    NEED_REFRESH=1
  fi

  # Also refresh if any requested file is missing
  if [[ "${NEED_REFRESH}" -eq 0 ]] && file_missing; then
    NEED_REFRESH=1
  fi
fi

# ---------------------------------------------------------------------------
# Refresh: update script + .mk files, write version file, re-exec
# ---------------------------------------------------------------------------

if [[ "${NEED_REFRESH}" -eq 1 ]]; then
  echo "[mk] Updating bootstrap-mk-common.sh and .mk files from ${MK_REPO}@${VERSION}" >&2
  mkdir -p "${REPO_ROOT}/scripts" "${MK_DIR}"

  # If we don't already know REMOTE_SHA (normal mode), resolve it now.
  # This only happens when we are *already* going online to download files.
  if [[ -z "${REMOTE_SHA}" ]]; then
    REMOTE_SHA="$(resolve_sha)"
    if [[ -z "${REMOTE_SHA}" ]]; then
      echo "[mk] WARNING: could not resolve SHA for ${EXPECTED};" \
           "version file will not contain a SHA." >&2
    fi
  fi

  # Fetch the exact commit the version file records, not the tag name:
  # raw.githubusercontent.com caches by URL, so right after a tag moves the tag
  # URL can still serve the previous commit's files, or a mix of both.
  REF="${REMOTE_SHA:-${VERSION}}"

  # Download everything into a staging directory first, and install only once
  # every download has succeeded: a failure part-way leaves the script, the .mk
  # files and the version file exactly as they were. The Makefile runs this
  # through $(shell ...), which ignores the exit status, so a half-updated .mk/
  # would otherwise be used silently. Staging inside MK_DIR keeps the final
  # moves same-filesystem renames.
  STAGE="$(mktemp -d "${MK_DIR}/.mk-common-stage.XXXXXX")"
  trap 'rm -rf "${STAGE}"' EXIT

  fetch() {
    curl -fsSL --retry 3 \
      "https://raw.githubusercontent.com/${MK_REPO}/${REF}/$1" \
      -o "${STAGE}/$2"
  }

  fetch scripts/bootstrap-mk-common.sh bootstrap-mk-common.sh
  for f in ${FILES}; do
    echo "[mk] Fetching ${f} from ${MK_REPO}@${VERSION}" >&2
    fetch ".mk/${f}" "${f}"
  done
  # In a directory of their own: a script may be called as the version file is.
  mkdir "${STAGE}/scripts"
  for f in ${SCRIPTS}; do
    echo "[mk] Fetching scripts/${f} from ${MK_REPO}@${VERSION}" >&2
    fetch "scripts/${f}" "scripts/${f}"
    if [[ "${f}" == *.sh ]]; then
      chmod +x "${STAGE}/scripts/${f}"
    fi
  done

  # Every download succeeded: install. From here on only renames happen. A name
  # listed twice is gone from the stage the second time.
  for f in ${FILES}; do
    [[ ! -f "${STAGE}/${f}" ]] || mv -f "${STAGE}/${f}" "${MK_DIR}/${f}"
  done
  for f in ${SCRIPTS}; do
    [[ ! -f "${STAGE}/scripts/${f}" ]] \
      || mv -f "${STAGE}/scripts/${f}" "${REPO_ROOT}/scripts/${f}"
  done

  # The version file goes last: if the install is interrupted, it still names
  # the previous commit and the next update refreshes again.
  # Format: "<repo>@<version> <sha>" (sha empty only if resolution failed), then
  # the scripts this run fetched
  if [[ -n "${REMOTE_SHA}" ]]; then
    printf '%s %s\n' "${EXPECTED}" "${REMOTE_SHA}" > "${STAGE}/version"
  else
    printf '%s\n' "${EXPECTED}" > "${STAGE}/version"
  fi
  if [[ -n "${SCRIPTS// /}" ]]; then
    # shellcheck disable=SC2086 # one name a word.
    printf 'scripts: %s\n' "$(printf '%s\n' ${SCRIPTS} | LC_ALL=C sort -u | paste -sd ' ' -)" >> "${STAGE}/version"
  fi
  mv -f "${STAGE}/version" "${MK_VERSION_FILE}"

  chmod +x "${STAGE}/bootstrap-mk-common.sh"
  mv -f "${STAGE}/bootstrap-mk-common.sh" "${SCRIPT_PATH}"

  # exec replaces this process and skips the EXIT trap, so clean up first.
  rm -rf "${STAGE}"
  trap - EXIT

  # Re-exec the freshly downloaded script so any new logic applies immediately
  exec "${SCRIPT_PATH}" "$@"
fi

# If we reach here in normal mode, script + .mk files are already up to date.
# Nothing else to do; Make just needed us for our side effects.
