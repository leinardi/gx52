i18n.gettext(gettext_package, preset: 'glib')

# The committed template has the messages of the sources, and the catalogs are well formed. Run on the
# host and, by the Flatpak build, in the GNOME SDK. What gettext cannot check is in
# meta/tests/translations.rs.
test(
    'translations',
    find_program(meson.project_source_root() / 'scripts' / 'i18n.sh'),
    args: ['check'],
    suite: ['lint'],
)
