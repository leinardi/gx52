# GX52 profiles

The profile data format: the TOML schema, where the files live, the default profiles, the active
profile and the profile order, validation and recovery, import and export, the legacy import from
GX52 0.7 and the migration policy. The device facts are in [protocol.md](protocol.md); where the
profile store sits in the app is in [architecture.md](architecture.md#persistence).

## Model

- A **profile** is the device state for **one device type**: `x52-pro` or `x52` (the device types
  of [protocol.md](protocol.md#device-ids-and-access)). A profile never applies to the other type.
- A profile is one of two **kinds**:
    - **single**: one set of mode settings; the mode selector on the stick changes nothing;
    - **per-mode**: three sets of mode settings, one per position of the mode selector (1, 2, 3);
      the selector picks the set.
- **Mode settings** are what may differ between modes: LED states, LED brightness, MFD
  brightness, MFD lines, shift, blink, the control names and the mode's own name. The **clocks and
  the date format** belong to the whole profile and are the same in every mode.
- One profile per device type is **active**: the one the device shows. Selecting a profile in the
  UI makes it active ([Active profile](#active-profile)).
- Each device type has exactly one **default profile**, with a stable id, that cannot be removed.
  It starts as a single profile.

Decided on 2026-11-09 in the M4 UI session
([ui.md](https://github.com/leinardi/gx52/blob/main/docs/internal/ui.md#profile-kinds)). It replaces
the per-type mode mapping that M3 built (three profile ids per device type), which never shipped:
schema 1 and the GSettings keys are redefined without a migration, because nothing is published
before M8
([roadmap.md](https://github.com/leinardi/gx52/blob/main/docs/internal/roadmap.md#m3-follow-up-single-and-per-mode-profiles)).

## TOML schema (version 3)

One file holds one profile. A per-mode X52 Pro profile (a single profile has `kind = "single"` and
one `[settings]` table in place of the three `[mode_N]` tables):

```toml
schema_version = 3
device_type = "x52-pro"
name = "DCS World"
kind = "per_mode"            # "single" or "per_mode"
date_format = "dd-mm-yy"     # "dd-mm-yy", "mm-dd-yy" or "yy-mm-dd"

[clock_1]
source = "local"             # "local" or "utc"
use_24h = true

[clock_2]
source = { iana = "Europe/Rome" }
use_24h = true

[clock_3]
source = { fixed_offset_minutes = 345 }
use_24h = false

[mode_1]                     # [settings] in a single profile; [mode_2] and [mode_3] alike
name = "Navigation"          # optional, never in [settings]: the mode's name
led_brightness = 64          # 0–128, the wire value of protocol.md
mfd_brightness = 32          # 0–128
shift = false                # SHIFT label on the MFD (x52-pro only)
blink = false                # i and POV 1 LEDs blink (x52-pro only)

[mode_1.leds]                # x52-pro only
fire = "on"                  # single-colour: "off" or "on"
throttle = "on"
a = "green"                  # bi-colour: "off", "green", "red" or "amber"
b = "green"
d = "red"
e = "red"
t1_t2 = "amber"
t3_t4 = "amber"
t5_t6 = "amber"
pov_2 = "green"
i = "off"

[mode_1.mfd]
lines = [                    # exactly 3 entries
  { source = "text", text = "GX52" },
  { source = "last_button" },
  { source = "mode_name" },
]

[mode_1.names]               # optional: only the controls with a custom name
e = "Emerg. Lights"
throttle_hat_left = "Gear"
pov_1_up = "Pips: SYS"

# [mode_2], [mode_2.leds], [mode_2.mfd], [mode_3], ... with the same keys
```

An X52 profile has the same keys **except** `leds`, `shift` and `blink` in its mode settings: the
non-Pro has no individually controllable LEDs, and shift and blink are not sent to it until
verified ([protocol.md, "X52 (non-Pro)"](protocol.md#x52-non-pro)).

| Key | Type | Values | Notes |
| --- | --- | --- | --- |
| `schema_version` | integer | `3` | Read first; see [Validation and recovery](#validation-and-recovery) and [Migration policy](#migration-policy) |
| `device_type` | string | `"x52-pro"`, `"x52"` | Decides which keys exist |
| `name` | string | 1–64 characters after trimming, unique per device type | Shown in the UI |
| `kind` | string | `"single"`, `"per_mode"` | Decides whether the file has `[settings]` or `[mode_1]`–`[mode_3]` |
| `date_format` | string | `"dd-mm-yy"`, `"mm-dd-yy"`, `"yy-mm-dd"` | Field order of [protocol.md](protocol.md#usb-vendor-commands) |
| `clock_1.source` | string | `"local"`, `"utc"` |  |
| `clock_2.source`, `clock_3.source` | table | `{ iana = "<zone>" }` or `{ fixed_offset_minutes = <n> }` | See [Clocks](#clocks) |
| `clock_N.use_24h` | boolean |  | The 12/24 h flag is independent per clock |
| `<set>.led_brightness`, `<set>.mfd_brightness` | integer | `0`–`128` | `<set>` is `settings` or `mode_1`–`mode_3`. The wire scale of `0xb2` / `0xb1`. GX52 0.7 stored `0`–`32` and multiplied by 4; imported values are multiplied by 4 |
| `<set>.shift`, `<set>.blink` | boolean |  | `x52-pro` only |
| `<set>.leds.<name>` | string | single-colour `fire`, `throttle`: `"off"`, `"on"`; bi-colour `a`, `b`, `d`, `e`, `t1_t2`, `t3_t4`, `t5_t6`, `pov_2`, `i`: `"off"`, `"green"`, `"red"`, `"amber"` | `x52-pro` only. The set of names comes from the `x52` device model (the [LED bits](protocol.md#led-bits)). POV 1 is not stored: its LED is fixed green |
| `<set>.mfd.lines` | array of 3 tables | each `{ source = ... }`, see [MFD lines](#mfd-lines) |  |
| `mode_N.name` | string | the rules of a `"text"` MFD line, no control characters | Optional, since version 3; see [Mode names](#mode-names). Not in `[settings]` |
| `<set>.names.<control>` | string | the rules of a `"text"` MFD line, no control characters | Optional, since version 2; see [Control names](#control-names). The set of controls comes from the `x52` device model |

Every key but `names` and `mode_N.name` is required in a file the app writes. A missing key in a
file being read is handled like an out-of-range value (see below); a missing mode table gets the
type defaults for every field in it.

In Rust (`gx52` crate, with `serde` and `toml`): `DeviceType`, `ProfileKind`, `LedState`,
`DateFormat`, `ClockSource` and `MfdLine` are enums, never strings, past the parser. The mode
settings are one `ModeSettings` struct, held as `Single(ModeSettings)` or
`PerMode([ModeSettings; 3])`. `ClockSource` for clocks 2/3 is an externally tagged enum
(`Iana(String)` / `FixedOffsetMinutes(i16)`, `rename_all = "snake_case"`), which is exactly the
`{ iana = ... }` / `{ fixed_offset_minutes = ... }` shape. Reading is two-step, so one bad field
does not lose the whole profile: parse the document into a `toml::Table`, read `schema_version`,
`device_type` and `kind`, then convert field by field into the typed profile, collecting a list of
field problems instead of failing on the first.

**Changing the kind** (internal/ui.md): single → per-mode copies `[settings]` into all three modes;
per-mode → single keeps `[mode_1]`, after the user confirmed that modes 2 and 3 are dropped. It
drops the [mode names](#mode-names) too. The first can be undone right after it, until a mode
setting is edited.

### MFD lines

Each of the three lines has a **source** (decided in the M4 UI session, [ui.md](https://github.com/leinardi/gx52/blob/main/docs/internal/ui.md#mfd-view)):

| `source` | Extra keys | The line shows |
| --- | --- | --- |
| `"text"` | `text`: at most 16 bytes **after** conversion through the [MFD character set](protocol.md#mfd-character-set), and at most 64 characters as typed | The text. Characters without a glyph are stored as typed and converted (with the protocol.md fallback) when sent; the length is checked on the converted bytes. Combining marks take no byte on the MFD, so the 64-character limit is what keeps a line (and the file) small. The editor's entry stops accepting input at either limit, so it never saves a line the store would reject; a file with a longer text reports it out of range and the line shows nothing |
| `"empty"` |  | Nothing |
| `"profile_name"` |  | The active profile's name; one the app made up in a language the MFD has no letters for is shown in English (below) |
| `"last_button"` |  | The name of the most recently pressed button that is still held (the names of [protocol.md](protocol.md#hats-and-names), shortened to fit a line: "Trigger stage 1", "Scroll press", "Thr. hat left"; translated where the MFD can show the translation), POV 1 directions included; the mode selector positions (keys 715–717, always one held) never count. The control's [custom name](#control-names) in the mode shown replaces the built-in one. Empty when none is held, except that a wheel notch stays on the line for 0.7 s after its release ([Control names](#control-names)) |
| `"mode_name"` |  | Since version 3, per-mode profiles only: the [name](#mode-names) of the mode shown, else its built-in name, "Mode 1" to "Mode 3" (translated where the MFD can show the translation) |

The dynamic sources are resolved on the main thread into the desired device state
([architecture.md](architecture.md#state-model)), which still carries three lines of text. **Every
dynamic value** (profile, button or mode name, in any language) is converted through the MFD
character set with its fallback and then cut to 16 bytes, at a character boundary of the converted
bytes, before it goes into the state. The UI's simulated display shows the same text, so nothing
differs from the device.

The MFD has no Cyrillic or Chinese letters and no `ł` or `ß`: they would all be `?`. So text the app
makes up falls back to English there, while the rest of the UI stays translated:

- **Button names:** the English names all fit a line. A translation that is longer than 16 bytes, or
  that has a character shown as `?`, is replaced by the English name. A letter shown as its base
  letter (`š` as `s`) is fine.
- **Mode names:** the built-in "Mode 1" to "Mode 3" follow the rule of the button names. A name the
  user gave a mode is shown as it is.
- **Profile names the app generates** ("Default", "New profile" and "Unnamed profile", with or
  without a `(2)` suffix): when the translation has a character shown as `?`, the line shows the
  English name with the same suffix. The suffix is never cut, the name before it is:
  "Unnamed prof (2)". The saved name does not change.

Every other profile name is the user's own text and is shown as it is, `?` included. The saved name
alone does not say who wrote it, which has two effects: a name the user typed that equals a generated
one in the current language counts as generated; and once the desktop's language changes, a name
generated in the old language counts as the user's.

The `"mode"` source ("Mode 2" on a line) was retired on 2026-11-10, before any release: the MFD
always shows the mode selector's position in its own MODE area, so a text line repeated it. A file
that still has it reports an unknown value and that line shows nothing until it is edited. The
`"mode_name"` source is not that one back: it shows a name the user chose, which the MFD does not
show by itself, and falls back to the mode's number only until there is one.

### Control names

Requested in [issue #42](https://github.com/leinardi/gx52/issues/42) and decided on 2026-11-19; the
UI is the Names view of
[ui.md](https://github.com/leinardi/gx52/blob/main/docs/internal/ui.md#names-view). It is **schema
version 2**: the key below is new, and every other key keeps its meaning.

Each mode settings table (`[settings]` or `[mode_1]`–`[mode_3]`) gets an optional `names` table
from control to custom name; a control without a name is left out:

```toml
[mode_1.names]
e = "Emerg. Lights"
throttle_hat_left = "Gear"
pov_1_up = "Pips: SYS"
```

The app writes the names in the order of the controls' list above, after the `mfd` table, and
writes no `names` table for a set without names.

- **Controls:** every button but the mode selector positions, plus the four POV 1 directions. The
  keys are `trigger_stage_1`, `trigger_stage_2`, `fire`, `a`, `b`, `c`, `d`, `e`, `pinkie`, `t1`–`t6`,
  `mouse_button`, `scroll_down`, `scroll_up`, `scroll_press`, `pov_2_up` (`_right`, `_down`,
  `_left`), `throttle_hat_up` (`_right`, `_down`, `_left`), `clutch`, `function`, `start_stop`,
  `reset`, `page_up`, `page_down`, `up`, `down`, `select` and `pov_1_up` (`_right`, `_down`,
  `_left`): 40 on the X52 Pro. The `x52` type has no `page_up`, `page_down`, `up`, `down` and
  `select` ([protocol.md](protocol.md#x52-non-pro)), so 35. The key set comes from the `x52`
  device model, as the LED names do.
- **Value:** the rules of a `"text"` MFD line: at most 16 bytes after conversion and at most 64
  characters as typed, stored as typed; and no control character (a NUL would cut the name in the
  editor, which the MFD shows as `?`). An empty or whitespace-only name is no name and is not
  written. Custom names are never translated.
- **Per mode:** names are a mode setting, so changing the kind copies or drops them like the rest.
  The clocks stay the only shared settings.
- **Shown by** the `"last_button"` line, which shows the custom name of the held control in the
  mode shown, else its built-in name (in English where the MFD cannot show the translation,
  [MFD lines](#mfd-lines)), through the same conversion and 16-byte cut; and by the input
  tester, next to the built-in name. No name changes while the pinkie is held: GX52 maps no
  controls, so a second name would not match a second action.
- **Wheel notches** (`scroll_down`, `scroll_up`, `page_up`, `page_down`, `up`, `down`) are a
  press and a release a few milliseconds apart ([protocol.md](protocol.md#buttons)), too short to
  read. The `"last_button"` line keeps a notch's name, custom or built-in, for **0.7 s** after it,
  unless another control is pressed first; another notch restarts the time. A held control below
  it is shown again when the time ends.
- **Validation:** a name out of range is rejected per name (the control falls back to its built-in
  name) and reported, like an out-of-range value; an unknown control key, or one the device type
  lacks, is ignored and reported like an unknown key. A `names` table in a version 1 file is an
  unknown key: version 1 has no names, so they are not loaded.
- **Migration** `1 → 2`: only `schema_version` changes; a version 1 profile has no names. As the
  [migration policy](#migration-policy) says, the commit is a `feat` and the release notes say
  that profiles saved by the new version are read-only in GX52 1.0.x.

### Mode names

Requested in [issue #86](https://github.com/leinardi/gx52/issues/86) and decided on 2026-12-23; the
UI is described in
[ui.md](https://github.com/leinardi/gx52/blob/main/docs/internal/ui.md#mode-names). It is **schema
version 3**: the key and the line source below are new, and everything else keeps its meaning.

- **Key:** `name` in `[mode_1]`–`[mode_3]`, the first key of the table, left out for a mode without
  a name. A single profile has no modes to name, so `[settings]` has no `name` and its lines no
  `"mode_name"` source.
- **Value:** the rules of a [control name](#control-names): at most 16 bytes after conversion and at
  most 64 characters as typed, no control character, and blank for no name.
- **Changing the kind:** per-mode → single drops the names. A `"mode_name"` line becomes a `"text"`
  line with mode 1's name, or `"empty"` when mode 1 has none: "Mode 1" would be wrong in the other
  positions of the selector.
- **Validation:** a name out of range is rejected and reported, and the mode has no name. In a
  version 1 or 2 file, or in `[settings]`, `name` is an unknown key and `"mode_name"` an unknown
  value.
- **Migration** `2 → 3`: only `schema_version` changes; an older profile has no mode names. Profiles
  saved by the new version are read-only in GX52 1.2.0 and earlier.

## Clocks

- **Clock 1** shows `local` time (the system zone, following its daylight saving) or `utc`.
- **Clocks 2 and 3** have a tagged source:
    - `{ iana = "Europe/Rome" }`: a geographic zone from the runtime's tz database, read through
      `jiff` (desk research: GNOME 51 ships `/usr/share/zoneinfo`), with its daylight saving
      transitions. The Clocks view picks one from the same database's `zone.tab` and `iso3166.tab`
      ([ui.md](https://github.com/leinardi/gx52/blob/main/docs/internal/ui.md#clocks-view)), but any
      name the database knows is valid;
    - `{ fixed_offset_minutes = 345 }`: a fixed offset from UTC in minutes, `−720`–`+840` (UTC−12:00
      to UTC+14:00, the range GX52 0.7 offered). A fixed offset has **no daylight saving**.
- What is sent: the device only knows clock 1's time and offsets from clock 1, so the app sends
  `clock N offset − clock 1 offset`, normalised as [protocol.md](protocol.md#usb-vendor-commands)
  describes. That is a property of the wire, not of the profile.

**Legacy offsets** (GX52 0.7 stored minutes from UTC) are imported **unchanged** as
`fixed_offset_minutes`. They are never guessed into a geographic zone: `-240` could be New York in
summer or Santiago in winter, and the app cannot tell. The user can switch a clock to a zone after
the import.

Worked examples, clock 1 on `local` with the system zone at UTC+1 (Central European winter time):

| GX52 0.7 value | Imported as | Meaning | Offset sent from clock 1 |
| --- | --- | --- | --- |
| `-240` | `{ fixed_offset_minutes = -240 }` | UTC−04:00, all year | `-240 − 60 = -300` |
| `480` | `{ fixed_offset_minutes = 480 }` | UTC+08:00, all year | `480 − 60 = +420` |
| `345` | `{ fixed_offset_minutes = 345 }` | UTC+05:45 (Nepal's offset; `Etc/GMT±N` cannot express it) | `345 − 60 = +285` |

In summer (UTC+2) the same profile sends `-360`, `+360` and `+225`: the profile is unchanged, the
offsets from clock 1 move because clock 1 moved.

**Round-trip tests:** for each sample legacy row and each worked example above, legacy row → profile
→ TOML → profile gives the same profile, and the TOML matches a stored expected file.

## Files

- **Directory:** `glib::user_config_dir().join("gx52/profiles")`, i.e.
  `$XDG_CONFIG_HOME/gx52/profiles/`.
- **One file per profile**, named `<id>.toml`. The id is stable for the profile's whole life and is
  not its name, so renaming never renames the file.
    - Default profiles: `x52-pro-default` and `x52-default`.
    - Other profiles: a random UUID (`glib::uuid_string_random()`), lowercase.
    - A file whose name ends in `.toml` but whose stem is not a valid id (only lowercase letters,
      digits and `-`) is ignored and reported, never touched. Files whose names do not end in
      `.toml` (`*.rejected-*`, `*.bak`, editor leftovers such as `x.toml~`) are ignored silently.
- **Saving:** an edit changes the profile in memory and on the device at once; its file is
  written 500 ms after the last edit, one write at a time per profile. Closing the window writes
  what is pending at once, and GX52 keeps running until every write is done. At the end of the
  session GX52 asks the session to wait while it writes; a forced logout can still stop it, which
  the atomic writes below make safe (the old file or the new one). A failed write is reported
  once and the edits stay in memory for the next one. An edit to a default profile whose file
  is bad cannot be confirmed once the window is closing or the session is ending, so it is then
  kept in memory only and logged.
- **Removing** takes the profile out of the list at once, with a toast that offers Undo; its file
  is deleted when the toast goes away or the window closes, after any write of it still running.
  Its name stays taken until then. A file that is deleted by hand is not a problem; a delete that
  fails puts the profile back. Undo and a failed delete both put it where it was: right after
  the profile that was before it, or at its old place when that one is gone too, whatever was
  created, moved or removed meanwhile. A removed active profile is made active again only if
  the user has not picked another profile since.
- **Atomic writes:** the new content is written to a temporary file in the same directory and
  renamed over the old one (`gio::File::replace_contents_future`, which does that), off the main
  thread. A crash leaves either the old file or the new one, never half of each. A **new** file
  (a missing default, an imported profile, a backup) is written to a temporary file that is then
  hard-linked to its name, so it never replaces an existing file. On a file system without hard
  links (vfat, exFAT, some FUSE mounts) it is created in place with create-new semantics instead:
  still never over an existing file, but a crash can leave it incomplete. The store then reports
  it as unreadable and keeps it, and the legacy import reports a conflict instead of counting it
  as imported.
- **Size limits:** a profile file (and an import file) larger than 64 KiB is not parsed; it is
  handled like a malformed file. A valid profile is well under 2 KiB. A legacy database larger than
  16 MiB is not opened and is handled like an unreadable one.
- **Production and Devel** are isolated by the Flatpak sandbox: each app ID has its own config
  directory, `~/.var/app/com.leinardi.gx52/config/gx52/profiles/` and
  `~/.var/app/com.leinardi.gx52.Devel/config/gx52-devel/profiles/` (directory name below).
- **Host Devel builds** (`meson devenv` or a source install of the Devel profile) are not
  sandboxed and would share `~/.config/gx52/` with a host production build. Decision: the Devel
  profile uses the directory name `gx52-devel` instead of `gx52`, taken from the build profile in
  `src/config.rs` (its constants are set by Meson through the environment), so a Devel build
  writes to `~/.config/gx52-devel/profiles/` on the host and to the path above in its Flatpak.
- **Legacy database lookup**, separate from the new store:
  `glib::user_config_dir().join("gx52/gx52.db")`, the path GX52 0.7 used, for every build profile.
  It is never opened, modified or deleted, so users can go back to `0.7.6`. The import reads it,
  with its `-journal` or `-wal` file when there is one, into
  memory, and reads the whole set again until two reads in a row agree (up to five reads, 200 ms
  apart). Two identical reads mean that every file, as read, was on disk at the same moment, so a
  rollback between the copy of the database and the copy of its journal can never produce
  uncommitted pages without the journal that undoes them. When the files keep changing (GX52 0.7
  is running and writing them) the import is **deferred**: the flag stays unset, a toast asks to
  close GX52 0.7, and the next start tries again. The agreed set is written to a private temporary
  directory and the copy is opened. A GX52 0.7 that stopped in the middle of a write leaves a hot
  journal that SQLite has to roll back before anything can be read, which a read-only open cannot
  do; the copy can, and a running GX52 0.7 never holds a lock on it. Inside the production
  Flatpak that is `~/.var/app/com.leinardi.gx52/config/gx52/gx52.db`, the file the automatic import
  finds; a source-install database in `~/.config/gx52/gx52.db` is outside the sandbox and needs the
  documented manual copy (R10). A host Devel build reads the host's `~/.config/gx52/gx52.db`, which
  is safe because only a copy is read.

## Defaults

- **One default profile per device type**, ids `x52-pro-default` and `x52-default`, named "Default".
  It cannot be removed or change device type; it can be renamed, edited and changed to per-mode.
  It is created as a single profile.
- **Built-in values** (GX52 0.7's defaults, `gx52/model/*_profile.py` and `gx52/conf.py`): both
  brightness values `128`; on the X52 Pro every bi-colour LED green and Fire and Throttle on; clock
  1 `local`, 24 h; clock 2 `{ fixed_offset_minutes = -240 }`, clock 3 `{ fixed_offset_minutes = 480
  }`, both 24 h; date `yy-mm-dd`; shift and blink off; MFD lines empty. GX52 0.7's X52 table
  defaulted clock 1 to UTC while the Pro table used local time; GX52 uses `local` for both.
  A new profile is single and has these values. "New Per-Mode Profile", which created one with them
  in all three modes, was retired after 1.2.0: turning on "Separate Settings for Each Mode" in a new
  profile gives the same.
- **Built-ins always exist in memory:** each default profile exists in memory with its stable id
  even when its file is missing, unreadable or of a future schema, so every fallback of the
  [active profile](#active-profile) has a target. See [Persisting the default](#persisting-the-default).

### Legacy import

At the first start that finds `gx52.db`:

| Topic | Rule |
| --- | --- |
| Device type per table | `x52_pro_profile` rows become `x52-pro` profiles, `x52_profile` rows become `x52` profiles. Columns are read by name; extra columns are ignored |
| LED columns | Taken only from `x52_pro_profile`. `x52_profile` rows **never** take LED columns, even in the 2019 schema that has them |
| Per-type default | The row with `can_be_removed = 0` maps onto **that type's default profile** (its values replace the built-in values; the id stays `x52-…-default` and the name stays "Default", so `Default` / `Default Profile` is not carried over). If a table has more than one such row, the one with the lowest `id` is the default and the others are imported as normal profiles |
| Kind | Every imported row becomes a **single** profile (GX52 0.7 had no modes) |
| Other rows | Become new profiles with new ids, names kept; a name that clashes with an existing profile of the same type gets `(2)`, `(3)`, ... appended |
| Brightness scale | `led_brightness`, `mfd_brightness` × 4 (`0`–`32` becomes `0`–`128`) |
| Clock 2/3 offsets | Unchanged as `{ fixed_offset_minutes = n }` (see [Clocks](#clocks)) |
| Other columns | `clock_1_use_local_time` `1` → `local`, `0` → `utc`; `clock_N_use_24h` as is; `date_format` `'0'` → `yy-mm-dd`, `'1'` → `dd-mm-yy`, `'2'` → `mm-dd-yy`; LED text digits `'0'`/`'1'` → `off`/`on` for Fire and Throttle, `'0'`–`'3'` → `off`/`green`/`red`/`amber` for the others. `shift`, `blink` (not in GX52 0.7) off; MFD lines empty |
| Settings | Only `settings_launch_on_login` (→ the `autostart` key) and `settings_show_app_indicator` (→ the `run-in-background` key: in GX52 0.7 the indicator was what kept the app running with the window closed) are imported; all other keys are ignored |
| Bad values | A value outside its range (a brightness above `32`, an offset outside `−720`–`+840`, an unknown enum digit) gets the type default for that field and is listed in the import report; the row is still imported. A name is trimmed; an empty one becomes "Imported profile", one over 64 characters is cut to 64, and the result is made unique as above |
| Existing files | The import never overwrites a profile file. If a default profile's file already exists when the import runs, the legacy default row is imported as a normal profile with a unique name instead |

The result is reported once: a toast "Imported N profiles from GX52 0.7". When values were
replaced or a row was not imported, the toast has a "Details" button with the list.
`current_profile` is empty in the GX52 0.7 databases, so nothing is imported for the selected
profile: the default profile is active after the import. Test fixtures are two small databases reproducing
both GX52 0.7 schemas, created by the test suite.

**Done flag.** The GSettings key `legacy-import-done` (`b`, default `false`) records that the import
is over. The import is due while the flag is unset and there is a `gx52.db` or a saved plan (below).
With neither, nothing happens and the flag stays unset, so a database copied in later (R10) is still
imported.

**Restart safety.** A start can stop between two file writes, and the next start must give the same
profiles as one clean run:

- **Plan first.** Before writing any profile, the import reads every row and decides its target
  (the type's default id when that default's file does not exist yet, otherwise a new random id), its
  final name and its file contents. It saves this plan atomically to `legacy-import.toml` in the
  app's config directory (`gx52/` or `gx52-devel/`, next to `profiles/`, outside the store's
  scan). Collisions are resolved once, there, and every retry reuses the saved plan instead of
  planning again.
- **Execute.** Each planned file is created with create-new semantics, never over an existing file.
  On a retry, a target that holds exactly the planned contents counts as done. A target that holds
  anything else was written by someone else since planning: it is kept and reported as not
  imported. Only ids the plan assigned are ever checked, so an unrelated file never stands in for an
  imported row. A plan file that cannot be read is logged and the import plans again; at worst
  that duplicates a profile, never loses one.
- **Two kinds of failure.** A **database** failure (too large, unreadable even as a copy, not a
  GX52 database) is final: the flag is set, nothing is written, and the toast says so. A **write**
  failure (an I/O error in the config directory) leaves the flag unset, and the next start resumes
  from the plan.
- The settings are applied and the flag is set only after every planned entry is written or
  skipped. Only once the settings backend has written them (`g_settings_sync`) is the plan file
  saved again marked `completed`; it stays as the record of the import. An exit before that point
  leaves the plan unmarked, so the next start runs it again: every file is already in place, and
  the settings are applied again. A completed plan keeps the import from running again even if the
  flag is lost (a reset of the settings), so a profile removed after the import does not come back.
- **No built-in default while pending.** While the import is due and not over, the store keeps a
  missing default profile in memory only and does not write its file (see
  [Persisting the default](#persisting-the-default)). Otherwise a failed write of the imported
  default would be followed by a built-in file, and the next start would import the legacy default
  as a normal profile.

## Active profile

GSettings keys, one per device type, each the id of the active profile:

| Key | Type | Default |
| --- | --- | --- |
| `active-profile-x52-pro` | `s` | `'x52-pro-default'` |
| `active-profile-x52` | `s` | `'x52-default'` |

Resolution, when the device, the key or the store changes:

- an id that names a loaded, editable profile of the **same device type** is used;
- a missing id, an id of a profile that is not loaded (unreadable, newer schema, removed) or an id
  of a profile of the other type falls back to **that type's default profile**;
- the setting itself is left as it is, so the profile comes back when it loads again.

Removing the active profile sets the key to the default id. The mode selector picks the set of a
per-mode profile ([architecture.md](architecture.md#state-model)); with a single profile it changes
nothing.

## Profile order

GSettings keys `profile-order-x52-pro` and `profile-order-x52` (`as`, default `[]`): the ids of the
non-default profiles in the order the user set
([ui.md](https://github.com/leinardi/gx52/blob/main/docs/internal/ui.md#sidebar)). The default
profile is always first and never listed. Ids that name no loaded profile are skipped; loaded
profiles missing from the list follow it in name order. A new or imported profile is appended; a
duplicate is inserted right after its original (first in the list when the original is the default
profile).

## Validation and recovery

The rule above all the others: **a profile file is never overwritten or deleted because it could not
be read.** The app rewrites a file only when the user saves that profile, and only after the cases
below allow it.

The table applies to every profile file. For the two **default ids** (`x52-pro-default`,
`x52-default`) the rows that leave a profile unloaded or read-only (malformed, over the size limit,
newer schema) are replaced by [Persisting the default](#persisting-the-default): the built-in
default takes the id and is listed and editable as usual, the bad file is not listed separately, and
it is replaced only through the confirm-and-back-up path there.

| Case | Outcome | File |
| --- | --- | --- |
| Malformed TOML, over the size limit, not UTF-8, or a missing or wrong `schema_version` / `device_type` | The profile is not loaded. The problem is logged and shown once: one toast per start that lists every file that failed. Other profiles load normally. The file is listed greyed out by its file name under the device type its TOML names (`device_type` read on its own), or under every type when that cannot be read | Kept as is; deleted only when the user removes it from the list |
| Out-of-range value: brightness outside `0`–`128`, an MFD line over 16 bytes after conversion or not exactly 3 lines, `fixed_offset_minutes` outside `−720`–`+840`, an empty or too long name, a control name over a line's limits or with a control character (that control keeps its built-in name; a blank one is no name and not reported), a mode name likewise, a missing key | Rejected **per field**: that field gets the type default in memory, the rest of the profile loads. The problem is reported (log and the same toast) | Unchanged until the user saves the profile, which writes the corrected values |
| Unknown enum value: LED state, date format, clock 1 source, a clock 2/3 source tag, an MFD line source, the profile `kind` (read as `"single"`, from `[settings]`), an IANA zone the tz database does not know | Same as out of range | Same |
| A key the schema does not have, or a key the device type does not have (`[leds]` in an `x52` file, `names.page_up` in an `x52` file, `names` in a version 1 file, `mode_1.name` in a version 1 or 2 file) | Ignored in memory and reported | Same: the key is dropped only when the user saves |
| Duplicate name within a type | Loaded with `(2)`, `(3)`, ... appended in memory and reported | Same |
| `schema_version` newer than supported | Listed **read-only** with a message ("made by a newer GX52"). It cannot be edited, applied to the device or made active (the active profile falls back as above). It is never silently downgraded or re-saved in the old format | Never written |
| `schema_version` older than supported | Migrated in memory through the [migration functions](#migration-policy) and loaded | Rewritten only when the user saves, and only after the original is copied to `<id>.toml.schema-<old version>.bak` |

### Persisting the default

- If a default profile's file is **missing** (first start, or deleted by hand), it is written from
  the built-in values (or from the legacy default row, during the import), with the atomic write.
  The exception: while the legacy import is pending, the built-in values stay in memory and nothing
  is written (see [Legacy import](#legacy-import)).
- If it is **unreadable or of a future schema**, the file is preserved untouched. The built-in
  default is used in memory, and the problem is reported like any other failed file.
- **Edits to the default in that state** are saved only after the user explicitly confirms
  replacing the bad file in an `adw::AlertDialog`. Before writing, the bad file is copied to
  `<id>.toml.rejected-<timestamp>` (UTC, `YYYYMMDDTHHMMSSZ`), then the new file is written
  atomically. Cancelling keeps the edits in memory only.
- **Backups never overwrite backups:** if a `<id>.toml.rejected-<timestamp>` or
  `<id>.toml.schema-<N>.bak` name already exists, a counter is appended (`-2`, `-3`, ...) until the
  name is free. The copy is made with "create new file" semantics, so a race cannot overwrite
  either.
- **Nothing is overwritten automatically.** A default file with only per-field problems is handled
  like any other profile: fixed in memory, rewritten when the user saves.

## Import and export

- **Export** writes one profile, in the schema above, through `gtk::FileDialog` (the file chooser
  portal; no filesystem permission). The file has no id: the id belongs to the local store.
- **Import** reads one file through the same portal, with the same limits and validation as the
  store:
    - the import is started from one device type's profile list; a file whose `device_type` is the
      other type, or not a known type, is **refused with a message** that names the type the file is
      for;
    - a newer `schema_version` is refused with a message (it could only be read-only); an older one
      is migrated;
    - per-field problems are fixed to the type defaults and listed before the import is confirmed;
    - a name that clashes within the type gets `(2)`, `(3)`, ... appended. Only one import runs at
      a time, and the name is checked against the store again after the confirmation, right before
      the write; when a profile added meanwhile changed it, the user confirms the new name;
    - the imported profile gets a new random id and is never a default profile.
- **In the app:** "Import Profile…" in the main menu (Ctrl+O, the window action `win.import`, or
  `win.import-profile` with the device type, `x52-pro` or `x52`) and "Export…" in a profile's row
  menu (Ctrl+Shift+E, or `win.export-profile` with the profile id). Reading and checking the file
  and writing the imported one run off the main thread. A file without problems whose name is
  free is imported at once, with a toast; otherwise an `adw::AlertDialog` names the profile and
  lists every problem or the new name, and only "Import" writes anything. The name is checked
  again on the main thread after every wait and reserved in the same step as the write starts, so
  a profile created or renamed meanwhile is never given the same name; a name that changed asks
  again.

## Migration policy

- `schema_version` is one integer, incremented by **every** change to the schema: a new key, a
  removed or renamed key, a changed meaning or range. Then an app always knows whether it
  understands a file completely.
- For each step there is one pure function `vN → vN+1` over the parsed table, with fixture files of
  version N and the expected result as tests. Loading an older file runs the steps in order, in
  memory.
- No migration ever goes down. An older app shows a newer file read-only (above), so profiles made
  by a newer GX52 survive a downgrade untouched.
- A migrated file is written only on the user's save, after the `<id>.toml.schema-<N>.bak` copy. The
  copy is a snapshot from before the upgrade, not a way back: restoring it loses every later edit,
  and a profile created, duplicated or imported after the upgrade has none.
- A schema bump is a user-visible change: its commit is a `feat` or `fix` (AGENTS.md, "Commit
  messages"), and the release notes say that profiles saved by the new version cannot be edited by
  older ones.

<!-- markdownlint-configure-file { "ul-indent": { "indent": 4 } } -->
