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
# Captures the metainfo screenshots with the installed Devel Flatpak (`make screenshots` installs
# it first): the app's screenshot mode (src/screenshots/) runs on a private headless weston, in an
# environment built from scratch, so the host's desktop, locale, theme and scale never reach the
# shots. Every PNG the metainfo names must come out of the run.
#
# With --locale it captures every page and dialog in one language of po/LINGUAS instead, whole, to review
# its translation. The app compares two labels with the catalog before the first picture, so a run
# whose translation is not on screen fails rather than saving English pictures. --lc-all runs it under
# another locale of that language, such as de_DE, which is not UTF-8. The pictures show the translations of
# the installed app: after editing a catalog, use `make locale-screenshots`, which installs it first.
#
# With --demo it captures the frames of the demo video instead, and encodes them with ffmpeg.
#
# Usage: scripts/screenshots.sh [OUTPUT_DIR]          (default: data/screenshots)
#        scripts/screenshots.sh --locale TAG [--lc-all LOCALE] [OUTPUT_DIR]
#                                                     (default: _locale-screenshots/TAG)
#        scripts/screenshots.sh --demo [OUTPUT_FILE]  (default: _demo/gx52-demo.mp4)

set -euo pipefail

readonly APP_ID=com.leinardi.gx52.Devel
readonly METAINFO=data/com.leinardi.gx52.metainfo.xml.in.in
# How long weston gets to accept a client, polled every 100 ms.
readonly WESTON_TRIES=100

die() {
    printf 'screenshots: %s\n' "$*" >&2
    exit 1
}

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
run=--screenshots
limit=180
# What the app runs under; an untranslated run is in English because gettext looks nothing up in C.
locale=C.UTF-8
expected=()
# The output is larger than the widest shot (src/screenshots/mod.rs, WIDE), at scale 1.
weston_width=1600
weston_height=1200
if [[ ${1:-} == --demo ]]; then
    run=--demo
    limit=960
    shift
elif [[ ${1:-} == --locale ]]; then
    run=--locale-screenshots
    # The shots are taller (src/screenshots/capture/locale.rs, NAMES_WIDE).
    weston_height=4100
    language=${2:-}
    shift "$(($# < 2 ? $# : 2))"
    grep -qxF -- "$language" < <(grep -v '^#' "$repo/po/LINGUAS" | tr -s ' ' '\n') ||
        die "\"$language\" is not a language of po/LINGUAS (LOCALE=TAG)"
    case $language in
        cs) locale=cs_CZ.UTF-8 ;;
        sv) locale=sv_SE.UTF-8 ;;
        uk) locale=uk_UA.UTF-8 ;;
        *_*) locale=$language.UTF-8 ;;
        de | es | fr | it | nl | pl | ru) locale=${language}_${language^^}.UTF-8 ;;
        *) locale='' ;;
    esac
    if [[ ${1:-} == --lc-all ]]; then
        locale=${2:?--lc-all needs a locale}
        shift 2
    fi
    [[ -n $locale ]] || die "no locale is known for $language: add it above, or pass --lc-all"
fi
# A relative output is the caller's; the default is the repository's.
if [[ $run == --demo ]]; then
    video=$(realpath -m "${1:-$repo/_demo/gx52-demo.mp4}")
    out=$(dirname "$video")
elif [[ $run == --locale-screenshots ]]; then
    out=$(realpath -m "${1:-$repo/_locale-screenshots/$language}")
else
    out=$(realpath -m "${1:-$repo/data/screenshots}")
fi
cd "$repo"

: "${XDG_RUNTIME_DIR:?XDG_RUNTIME_DIR must be set}"
[[ -d $XDG_RUNTIME_DIR ]] || die "XDG_RUNTIME_DIR $XDG_RUNTIME_DIR is not a directory"
command -v weston >/dev/null || die "weston is not installed"
command -v flatpak >/dev/null || die "flatpak is not installed"
command -v python3 >/dev/null || die "python3 is not installed"
if [[ $run == --demo ]]; then
    command -v ffmpeg >/dev/null || die "ffmpeg is not installed"
fi

# The translation of $1 in the catalog of $language; fails when it is missing or the English.
translation() {
    msgfmt --output-file=- "po/$language.po" | python3 -I -c '
import gettext, sys
text = gettext.GNUTranslations(sys.stdin.buffer).gettext(sys.argv[1])
if text == sys.argv[1]:
    sys.exit(1)
sys.stdout.buffer.write(text.encode())
' "$1" || die "po/$language.po does not translate \"$1\", which shows that the run is translated"
}

if [[ $run == --locale-screenshots ]]; then
    command -v msgfmt >/dev/null || die "msgfmt is not installed (gettext)"
    test_input=$(translation 'Test input')
    green=$(translation Green)
    expected=("--env=GX52_EXPECT_TEST_INPUT=$test_input" "--env=GX52_EXPECT_GREEN=$green")
fi

mapfile -t shots < <(grep -oE 'data/screenshots/[a-z0-9-]+\.png' "$METAINFO" | sed 's|.*/||')
((${#shots[@]} > 0)) || die "$METAINFO names no screenshot"

# The one name of the compositor's socket: weston, the probe and the app all use it.
readonly SOCKET="gx52-shots-$$"
readonly SOCKET_PATH="$XDG_RUNTIME_DIR/$SOCKET"
[[ -e $SOCKET_PATH ]] && die "$SOCKET_PATH already exists"

# The environment the compositor and the app start from: what flatpak run needs, nothing else.
base_env=(
    "HOME=$HOME"
    "PATH=$PATH"
    "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR"
)
if [[ -n ${DBUS_SESSION_BUS_ADDRESS:-} ]]; then
    base_env+=("DBUS_SESSION_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS")
fi

mkdir -p "$out"
capture=$(mktemp -d "$out/.capture.XXXXXX")
weston_log=$(mktemp)
weston_pid=
cleanup() {
    if [[ -n $weston_pid ]]; then
        kill "$weston_pid" 2>/dev/null || true
        wait "$weston_pid" 2>/dev/null || true
    fi
    rm -rf "$capture" "$weston_log"
}
trap cleanup EXIT

env -i "${base_env[@]}" weston --no-config --backend=headless --socket="$SOCKET" \
    --width="$weston_width" --height="$weston_height" --scale=1 --idle-time=0 \
    >"$weston_log" 2>&1 &
weston_pid=$!

weston_failed() {
    printf 'screenshots: %s; weston log:\n' "$1" >&2
    cat "$weston_log" >&2
    exit 1
}

# Ready once weston is alive and a client connection to the socket succeeds.
ready=false
for ((try = 0; try < WESTON_TRIES; try++)); do
    kill -0 "$weston_pid" 2>/dev/null || weston_failed "weston exited"
    if python3 -I -c 'import socket, sys; socket.socket(socket.AF_UNIX).connect(sys.argv[1])' \
        "$SOCKET_PATH" 2>/dev/null; then
        ready=true
        break
    fi
    sleep 0.1
done
$ready || weston_failed "weston did not accept a client in $((WESTON_TRIES / 10)) s"

# Every variable the app reads is set or unset here, over anything the sandbox would pass on. An
# empty GTK_THEME is not the same as none: it drops the libadwaita and app stylesheets.
# LC_ALL is flatpak's own: in the C locale it refuses the expected labels, which are not ASCII.
env -i "${base_env[@]}" LC_ALL=C.UTF-8 WAYLAND_DISPLAY="$SOCKET" \
    timeout --kill-after=10 "$limit" flatpak run \
    --env=LC_ALL="$locale" --env=LANG="$locale" --unset-env=LANGUAGE "${expected[@]}" \
    --env=GSETTINGS_BACKEND=memory --env=GDK_BACKEND=wayland --env=GSK_RENDERER=cairo \
    --unset-env=GTK_THEME --unset-env=GDK_SCALE --unset-env=GDK_DPI_SCALE \
    --unset-env=GTK_DEBUG \
    --env=ADW_DEBUG_COLOR_SCHEME=prefer-light --env=ADW_DEBUG_HIGH_CONTRAST=0 \
    --env=ADW_DEBUG_ACCENT_COLOR=blue \
    --nosocket=x11 --nosocket=fallback-x11 --nodevice=all --filesystem="$capture" \
    "$APP_ID" "$run" "$capture" ||
    die "the screenshot run failed"

# The frames are twice the window's size, 30 a second (src/screenshots/demo.rs). A video has no
# transparency: the window's rounded corners are filled, and the outline around it cut off.
encode() {
    local corner='w=16:h=16:t=fill' sidebar=0xebebed content=0xfafafb
    local filter="scale=1800:1440:flags=lanczos,split[shape][frame];"
    filter+="[shape]drawbox=t=fill:color=${sidebar}[back];[back][frame]overlay,"
    filter+="drawbox=x=0:y=0:color=$sidebar:$corner,"
    filter+="drawbox=x=0:y=ih-16:color=$sidebar:$corner,"
    filter+="drawbox=x=iw-16:y=0:color=$content:$corner,"
    filter+="drawbox=x=iw-16:y=ih-16:color=$content:$corner,"
    filter+="crop=1796:1436:2:2,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p"
    ffmpeg -nostdin -v error -y -framerate 30 -i "$capture/demo-%04d.png" \
        -filter_complex "$filter" -c:v libx264 -crf 18 -preset slow \
        -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv \
        -movflags +faststart "$1"
}

if [[ $run == --demo ]]; then
    encode "$capture/demo.mp4" || die "the video could not be encoded"
    mv -f "$capture/demo.mp4" "$video"
    printf 'screenshots: saved %s\n' "$video"
    exit 0
fi

if [[ $run == --locale-screenshots ]]; then
    # Pictures of an earlier run, whose shots may have had other names, would be reviewed as current.
    # Only in the default directory, which holds nothing else: another directory is the caller's, so the
    # names of this run's pictures are printed, to tell them from what was there.
    [[ $out == "$repo/_locale-screenshots/$language" ]] && rm -f "$out"/*.png
    pages=("$capture"/*.png)
    mv "${pages[@]}" "$out/"
    printf 'screenshots: saved the pages in %s: %s into %s\n' "$locale" "${pages[*]##*/}" "$out"
    exit 0
fi

for shot in "${shots[@]}"; do
    [[ -f $capture/$shot ]] || die "the run did not save $shot"
done
for shot in "${shots[@]}"; do
    mv -f "$capture/$shot" "$out/$shot"
done
printf 'screenshots: saved %s into %s\n' "${shots[*]}" "$out"
