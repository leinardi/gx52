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
# The local files a Flatpak manifest, or a module file it includes, refers to, one a line as
# "KIND<TAB>PATH", each path as written, relative to the file's own directory. KIND is
#
#   json    a module file or a list of sources (a string in a "modules" or "sources" list), whose
#           own references count too;
#   file    a patch, or a "file" source, copied as it is;
#   local   a "dir" source, or any other source with a "path" (a local git or archive): a payload
#           cannot hold it.
#
# Read by scripts/flathub-manifest.sh, which writes the payload, and scripts/flathub-release.sh,
# which checks one, so both compute the same set.

[
  (.. | objects | .modules? | arrays | .[] | strings | ["json", .]),
  (.. | objects | .sources? | arrays | .[] | strings | ["json", .]),
  (.. | objects | select(.type? == "patch") | ((.path? | strings), (.paths? | arrays | .[] | strings)) | ["file", .]),
  (.. | objects | select(.type? == "file") | (.path? | strings) | ["file", .]),
  (.. | objects | select(.type? as $type | $type != "patch" and $type != "file" and ($type | type) == "string")
    | (.path? | strings) | ["local", .])
]
| unique[]
| @tsv
