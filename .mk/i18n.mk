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

ifndef MK_LOCAL_I18N_INCLUDED
MK_LOCAL_I18N_INCLUDED := 1

# Local snippet (NOT part of make-common): the translation template and the catalogs of po/, always
# through scripts/i18n.sh, which says why Meson's own targets are not used. Needs gettext.

.PHONY: i18n-update
i18n-update: ## Extract the strings into po/gx52.pot and merge them into every catalog
	scripts/i18n.sh update

.PHONY: i18n-check
i18n-check: ## Fail unless po/gx52.pot matches the sources and every catalog is well formed
	scripts/i18n.sh check

endif  # MK_LOCAL_I18N_INCLUDED
