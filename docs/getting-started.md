# Getting started

Install GX52 and give it access to your HOTAS (the stick and the throttle), that's it. Building it
yourself is described in [Building from source](building.md).

## Install

### Flathub

GX52 is on [Flathub](https://flathub.org/apps/com.leinardi.gx52). With
[Flatpak set up](https://flatpak.org/setup/):

```bash
flatpak install flathub com.leinardi.gx52
flatpak run com.leinardi.gx52
```

GX52 runs on Wayland and X11, and does not need GNOME. The Flatpak has no network access. It can
reach your devices, which it needs for the HOTAS, but not your files: importing and exporting a
profile goes through the file chooser. See
[the full list of permissions](architecture.md#sandbox-and-permissions).

Flathub is the only official channel: there are no `.deb` or Snap packages. Distribution packagers
are welcome; the build is plain Meson and Cargo (see [Building from source](building.md)).

### Beta

New versions are published on the Flathub beta channel first, for testing:

```bash
flatpak remote-add --if-not-exists flathub-beta https://flathub.org/beta-repo/flathub-beta.flatpakrepo
flatpak install flathub-beta com.leinardi.gx52
```

The beta and the stable version use the same profiles. **Export your profiles before you try a
beta:** once a newer version has saved a profile, an older one may not be able to load it. It then
lists the profile as made by a newer GX52 and leaves the file alone.

The Default profile is different: the older version shows it with the built-in settings, and asks
before it replaces the file when you change something. Choose **Cancel** to keep the newer file.

With both installed, quit GX52 (also from the tray), then start the version you want:

```bash
flatpak run --branch=beta com.leinardi.gx52
flatpak run --branch=stable com.leinardi.gx52
```

To remove the beta, run `flatpak uninstall com.leinardi.gx52//beta`. Branches are explained in the
[Flatpak command reference](https://docs.flatpak.org/en/latest/flatpak-command-reference.html).

## Supported devices

The X52 Pro is the device GX52 is developed and tested with. The plain X52 is supported on a best
effort basis: its individual LEDs cannot be set, and GX52 leaves out the LED blinking and the SHIFT
indicator until they are verified on one. An X52 owner has confirmed the names of its controls in
the input tester; the rest has not been tested on a device. Reports from X52 owners are welcome.

| Feature | X52 Pro | X52 |
| --- | --- | --- |
| LED colours, one by one | Yes | No |
| LED blinking, SHIFT on the display | Yes | No |
| LED and display brightness | Yes | Yes |
| Display text, clocks and date | Yes | Yes |
| Profiles, one setup per mode, custom names | Yes | Yes |
| Input tester, virtual mouse | Yes | Yes |

GX52 looks at the USB ID: `06a3:0762` is the X52 Pro, `06a3:0255` and `06a3:075c` are the X52. To
see yours, run `lsusb | grep -i 06a3`. A profile belongs to one model and cannot be used on the
other.

## Features

- LED colours and on/off states per LED, and the blinking of the i and POV 1 LEDs (X52 Pro), on a
  schematic of the stick, its base and the throttle, plus the LED and MFD brightness.
- MFD text per line, the SHIFT indicator (X52 Pro), and the three clocks with real time zones
  (daylight saving included) instead of minute offsets.
- Custom names for the controls, per mode, shown by the MFD's "Last button" line ("Emerg. Lights"
  for E).
- Profiles: a single set of settings, or one per position of the mode selector (1/2/3), each with a
  name of your own if you like, which an MFD line can show. Import and export as TOML files; the
  profiles of GX52 0.7 are imported on first start.
- A tray icon, running in the background and starting on login.
- An input tester: a live view of the axes, buttons, hats, toggles and the mode selector.
- A virtual mouse: the throttle's ministick moves the pointer, with left click, right click (press
  the wheel) and the wheel, with speed, curve, deadzone and wheel direction settings.
- Guidance in the app for the udev rule the HOTAS (and the virtual mouse) needs.

GX52 does not map buttons to keys and has no macros. Your games receive every button and axis
directly from the HOTAS, so you bind them in the game. The names you give the controls are for the
display and the input tester only.

## Device access (udev)

Without a udev rule the HOTAS's USB node belongs to root and GX52 cannot set anything. When it
cannot open the device, GX52 shows a page with the rule, where to put it and the commands to reload
udev; the virtual mouse's page in Preferences does the same for `/dev/uinput`. The rule uses
`TAG+="uaccess"`, so only the user of the active seat gets access, and GX52 never asks for root or
installs anything itself. The rule, line by line, is in
[protocol.md](protocol.md#udev-rule).

**If GX52 says "x52d is running":** `x52d` is the daemon of libx52, another program for the X52. It
sets the same LEDs, display and clocks, so the two overwrite each other. Use one of them. To stop
`x52d` and keep it off:

```bash
sudo systemctl disable --now x52d
```

## First steps

Plug in the HOTAS and look at the bottom left of the window:

| It says | It means |
| --- | --- |
| Connected | GX52 found the HOTAS. "Selector at 2" is the position of the mode selector |
| No permission | The HOTAS is there, but the [udev rule](#device-access-udev) is missing |
| x52d is running | Another program sets the same lights and display ([Device access](#device-access-udev)) |
| Not connected | GX52 sees no X52 or X52 Pro |

Until GX52 has seen a HOTAS once, the whole window says "Connect your X52 or X52 Pro" instead.

1. **Change something.** Pick a colour on the LEDs page (X52 Pro) or a line on the MFD page. The HOTAS
   changes at once, and GX52 saves the profile by itself.
2. **Give each mode its own setup.** A new profile uses the same settings in every mode, so the
   selector changes nothing. Turn on **Separate Settings for Each Mode** at the top of the page. Your
   settings are copied to all three modes; then change each one. All modes share the clocks. Turning
   it off again keeps mode 1 and removes modes 2 and 3.
3. **Show button names on the display.** On the MFD page, set a line to **Last button**. On the Names
   page, give the controls your own names, up to 16 characters.

## Running

### In the background

Keep GX52 running while you play. The clock of the HOTAS does not run by itself: GX52 sends the time
every minute. It also has to run to follow the mode selector and to show button names. After you quit
GX52, the lights and the text stay on the HOTAS, but nothing is refreshed any more: the clock freezes,
for example.

Closing the window does not stop GX52. To stop it, choose **Quit** in the main menu or press Ctrl+Q.
To make closing the window quit instead, turn off **Run in Background** in Preferences.

To get the window back, start GX52 again or use the tray icon. The tray menu also changes the
profile. GNOME shows no tray icons without an extension such as AppIndicator; GX52 still runs, and
GNOME lists it under Background Apps.

### Start on Login

**Start on Login** in Preferences starts GX52 without a window when you log in. If it turns itself
off, your desktop does not allow GX52 to run in the background, or has no working Background portal.
**How to Fix** in Preferences says which one, and what to do.

If it is not allowed, open Settings → Apps → GX52 on GNOME and allow it, or run this on any desktop:

```bash
flatpak permission-set background background com.leinardi.gx52 yes
```

Then turn the switch on again. Without this permission the desktop also closes GX52 soon after you
close its window.

### From the command line

`gx52 --hidden` starts in the background, without a window (the login autostart uses it). Logs go to
the terminal; set `RUST_LOG=debug` for more.

The GX52 0.7 command line options are gone: `--add-udev-rule` and `--remove-udev-rule` (GX52 no
longer writes host files; the guidance page shows the rule instead), `--autostart-on` and
`--autostart-off` (the switch in Preferences, through the Background portal), `--hide-window`
(now `--hidden`), and `--debug` and `--version` (set `RUST_LOG`; the About dialog shows the version).

## Where settings and profiles are stored

| Installation | Location |
| --- | --- |
| Flatpak | `~/.var/app/com.leinardi.gx52/config/gx52/` |
| From source | `$XDG_CONFIG_HOME/gx52/` (usually `~/.config/gx52/`) |

Profiles are TOML files in its `profiles/` directory; the preferences are GSettings keys.

**Moving from a source install of GX52 0.7 to the Flatpak:** the old profiles are in
`~/.config/gx52/gx52.db`, which the sandbox cannot read. Copy the file before the first start, and
GX52 imports it:

```bash
mkdir -p ~/.var/app/com.leinardi.gx52/config/gx52
cp ~/.config/gx52/gx52.db ~/.var/app/com.leinardi.gx52/config/gx52/gx52.db
```

### Back up or move your profiles

**One profile:** choose **Export…** in the menu of the profile (Ctrl+Shift+E). On the other computer,
choose **Import Profile…** in the main menu (Ctrl+O). The file is for one model: an X52 Pro profile
cannot be imported for an X52.

**All profiles:** quit GX52, then copy the folder. For the Flatpak:

```bash
cp -r ~/.var/app/com.leinardi.gx52/config/gx52/profiles ~/gx52-profiles
```

To put them back, quit GX52, copy the files into the same folder and start GX52 again. The order of
the list and the selected profile are not in these files.

### A profile is greyed out

GX52 could not use its file, and has not changed it. Select the profile to see why:

- **Made by a Newer GX52:** update GX52, and the profile works again.
- **This Profile File Is Damaged:** use **Show File** to repair the file or put back a copy, then quit
  and start GX52 again.

**Remove** deletes the file.

## Remove GX52

First export the profiles you want to keep: the uninstall command below deletes them with all
settings. Turn off **Start on Login** in Preferences and quit GX52. Then remove the app and the udev
rule:

```bash
flatpak uninstall --delete-data com.leinardi.gx52
sudo rm /etc/udev/rules.d/70-gx52.rules
sudo udevadm control --reload && sudo udevadm trigger
```
