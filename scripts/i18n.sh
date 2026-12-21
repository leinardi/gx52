#!/usr/bin/env bash
#
# Copyright 2026 Roberto Leinardi.
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# The translation template and the catalogs of po/. Both commands extract the strings the same way.
#
# Rust and Blueprint are read as C (--language=C). Left to itself, the GNOME SDK's gettext 1.0 detects
# Rust and drops messages of src/application/persistence.rs, so it and the host would extract different
# templates. That is also why this script is used and not Meson's gx52-pot and gx52-update-po targets, which
# leave the language to xgettext.
#
# Usage: scripts/i18n.sh update  write po/gx52.pot and merge it into every catalog
#        scripts/i18n.sh check   fail unless po/gx52.pot has exactly the messages of the sources and
#                                every catalog is well formed; writes nothing into the source tree

set -euo pipefail

export LC_ALL=C.UTF-8

die() {
    printf 'i18n: %s\n' "$*" >&2
    exit 1
}

cd "$(dirname "${BASH_SOURCE[0]}")/.."
readonly TEMPLATE=po/gx52.pot

for tool in xgettext msgattrib msgcat msgfmt msgmerge; do
    command -v "$tool" >/dev/null || die "$tool is not installed (gettext)"
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Extracts the strings of the files of po/POTFILES.in into $1.
extract() {
    local out=$1 path
    local -a code=() data=()
    while IFS= read -r path; do
        case $path in
            '' | '#'*) ;;
            *.rs | *.blp) code+=("$path") ;;
            *) data+=("$path") ;;
        esac
    done <po/POTFILES.in
    ((${#code[@]} > 0 && ${#data[@]} > 0)) || die "po/POTFILES.in lists no code or no data files"
    local -a common=(
        --from-code=UTF-8 --add-location=file --add-comments=Translators
        --package-name=gx52 --copyright-holder='Roberto Leinardi'
        --msgid-bugs-address=https://github.com/leinardi/gx52/issues
    )
    # C's own keywords include gettext, ngettext, pgettext and gettext_noop; Blueprint has _ and C_.
    xgettext "${common[@]}" --language=C --keyword=_ --keyword=C_:1c,2 \
        --output="$out" "${code[@]}" 2>"$work/log" || die "xgettext failed: $(<"$work/log")"
    # The desktop file, the schema and the metainfo are recognized by their names.
    xgettext "${common[@]}" --join-existing --output="$out" "${data[@]}" 2>"$work/log" ||
        die "xgettext failed: $(<"$work/log")"
}

# The message keys of the template $1, sorted: the contexts, the msgids and the plural msgids, whole. A
# string with a line break goes on over several quoted lines, which belong to the keyword above them.
keys() {
    msgcat --no-location --no-wrap --sort-output "$1" |
        awk '/^msgstr/ { key = 0 } /^(msgctxt|msgid|msgid_plural) / { key = 1 } key && /^(msg|")/'
}

languages() {
    grep -v '^#' po/LINGUAS || true
}

update() {
    local fresh=$work/fresh.pot language catalog
    extract "$fresh"
    # A template that differs only in its creation date is left alone.
    if [[ ! -f $TEMPLATE ]] ||
        ! diff -q -I '^"POT-Creation-Date: ' "$TEMPLATE" "$fresh" >/dev/null; then
        cp "$fresh" "$TEMPLATE"
    fi
    for language in $(languages); do
        catalog=po/$language.po
        [[ -f $catalog ]] || die "$catalog is missing"
        msgmerge --quiet --previous --add-location=file --output-file="$work/merged.po" \
            "$catalog" "$TEMPLATE"
        msgattrib --no-obsolete --output-file="$catalog" "$work/merged.po"
        msgfmt --statistics --output-file=/dev/null "$catalog" 2>&1 | sed "s/^/$language: /"
    done
}

check() {
    local language failed=0
    extract "$work/fresh.pot"
    [[ -f $TEMPLATE ]] || die "$TEMPLATE is missing: run make i18n-update"
    keys "$TEMPLATE" >"$work/committed"
    keys "$work/fresh.pot" >"$work/extracted"
    if ! diff -u --label "$TEMPLATE" --label sources "$work/committed" "$work/extracted" >&2; then
        printf 'i18n: %s does not match the sources: run make i18n-update\n' "$TEMPLATE" >&2
        failed=1
    fi
    for language in $(languages); do
        msgfmt --check --output-file=/dev/null "po/$language.po" || failed=1
    done
    return "$failed"
}

case ${1:-} in
    update) update ;;
    check) check ;;
    *) die "usage: scripts/i18n.sh update|check" ;;
esac
