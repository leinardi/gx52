# Profile fixtures

Profile files for the tests of `src/profile/` (`schema/tests.rs` and `store/tests.rs`), one per
case of [profiles.md, "Validation and recovery"](../../../docs/profiles.md#validation-and-recovery).
The tests copy them into a temporary directory under a profile id and check that loading never
changes them.

| File | Case |
| --- | --- |
| `valid-x52-pro.toml` | A complete single X52 Pro profile, in the layout the app writes |
| `valid-x52-pro-per-mode.toml` | The per-mode X52 Pro example of profiles.md, every MFD line source used, in the layout the app writes |
| `valid-x52.toml` | A complete X52 profile, in the layout the app writes |
| `valid-x52-pro-v1.toml` | `valid-x52-pro.toml` at schema version 1, before control names: migrated on load |
| `names-x52-pro-per-mode.toml` | A per-mode X52 Pro profile with control names that differ per mode, in the layout the app writes |
| `mode-names-x52-pro.toml` | A per-mode X52 Pro profile with names for modes 1 and 2 and lines that show them, in the layout the app writes |
| `valid-x52-pro-v2.toml`, `names-x52-pro-per-mode-v2.toml` | The files of those names at schema version 2, before mode names: migrated on load |
| `names-problems-x52.toml` | An `x52` file's names: a valid one, a value that is not a string, a blank one, one with a NUL, one over 16 bytes, `page_up` (X52 Pro only) and an unknown control |
| `names-in-v1.toml` | A schema version 1 file with a `[settings.names]` table, which version 1 does not have |
| `malformed.txt` | Not TOML (not named `.toml`, so the `check-toml` hook skips it) |
| `not-utf8.bin` | Not UTF-8 |
| `missing-schema-version.toml`, `wrong-schema-version.toml`, `zero-schema-version.toml` | No usable `schema_version` |
| `missing-device-type.toml`, `unknown-device-type.toml` | No usable `device_type` |
| `out-of-range.toml` | Brightness above `128`, an MFD line over 16 bytes, an offset above `840`, an empty name, a missing key |
| `two-mfd-lines.toml` | `mfd.lines` without exactly 3 entries |
| `unknown-values.toml` | An unknown LED state, date format, clock 1 source, IANA zone and clock source tag |
| `unknown-keys-x52.toml` | Keys the schema does not have, and `shift`, `blink` and `[leds]` in an `x52` file |
| `newer-schema.toml` | `schema_version = 99` |
| `unknown-kind.toml` | A `kind` that is neither `single` nor `per_mode` (read as single) |
| `missing-mode-table.toml` | A per-mode profile without `[mode_2]` |
| `other-kind-tables.toml` | A single profile with a `[mode_2]` table |
| `unknown-line-source.toml` | An unknown MFD line source, and a key a line source does not have |
| `line-text-too-long.toml` | Text lines of 16 bytes, of 17 bytes, and of 16 bytes after conversion |
| `line-text-missing.toml` | A text line without `text`, and a line that is not a table |

Cases built by the tests themselves: a file over the 64 KiB limit, duplicate names, a backup of an
older schema already in the folder, and default profile files that are bad, newer, or of the other
device type.
