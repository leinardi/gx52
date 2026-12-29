---
title: Home
template: home.html
hide: [navigation, toc]
home:
  text: Your X52, set up your way on Linux
  tagline: Choose the lights, the display text and the clocks of your Logitech (Saitek) X52 or X52 Pro, and save a setup for every game.
  logo: https://raw.githubusercontent.com/leinardi/gx52/main/data/icons/com.leinardi.gx52.svg
  actions:
    - { text: Get it on Flathub, link: https://flathub.org/apps/com.leinardi.gx52, primary: true }
    - { text: Getting started, link: getting-started/ }
---

<div class="rdt-showcase" markdown>

![The GX52 window: LED colours for the three modes of a Combat Flight
profile](https://raw.githubusercontent.com/leinardi/gx52/main/data/screenshots/leds.png)

</div>

<div class="rdt-install" markdown>

```bash
flatpak install flathub com.leinardi.gx52
flatpak run com.leinardi.gx52
```

The first time, GX52 shows you one udev rule to add. Copy it, load it, and there is no need to unplug
anything.

On a plain X52 you set the brightness, the display, the clocks and the names; its LEDs cannot be set
one by one. See [what works on each model](getting-started.md#supported-devices).

</div>

## Turn the mode selector, and the lights and display follow

One profile can hold a setup for each position of the selector. This one is for combat flight:

| Selector | The display shows | A button and T1/T2 lights |
| --- | --- | --- |
| 1, Air-to-air | `MASTER ARM ON`, `Air-to-air` | Red |
| 2, Navigation | `WPT 3 BULLSEYE`, `Navigation`, `Combat Flight` | Green |
| 3, Landing | `GEAR DOWN`, `FLAPS FULL`, `Combat Flight` | Amber |

Turn on **Separate Settings for Each Mode** in a profile, and give each mode a name. Prefer one setup
for everything? Leave it off.

## Put your own words on the display

Write the lines yourself, or set a line to **Last button**, and the display names the control you
hold.

<div class="rdt-gallery" markdown>

![The MFD page: a preview of the display with custom text, the mode name and the
time](https://raw.githubusercontent.com/leinardi/gx52/main/data/screenshots/mfd.png)
**Your own text.** The preview matches what the HOTAS shows.

![The Names page: the trigger is named Gun, A is Weapon Release and E is Emerg.
Lights](https://raw.githubusercontent.com/leinardi/gx52/main/data/screenshots/names.png)
**Button names.** Forgot what A does? Hold it and read the display.

![The Clocks page: local time, New York and
Tokyo](https://raw.githubusercontent.com/leinardi/gx52/main/data/screenshots/clocks.png)
**Three clocks.** Pick real time zones; daylight saving is handled for you.

![The input tester: axes, ministick, toggles, mode and
buttons](https://raw.githubusercontent.com/leinardi/gx52/main/data/screenshots/tester.png)
**Input tester.** See every button, axis and hat move, live.

</div>

## Works quietly behind your game

- **Your game keeps every button and axis.** GX52 reads the HOTAS without taking it over. You bind
  the controls in the game as usual; GX52 does not map buttons to keys.
- **Close the window and play.** GX52 keeps the clocks right and follows the mode selector in the
  background. It can also start when you log in.
- **Change profile from the tray**, on desktops that show tray icons.
- **Use the ministick as a mouse** when you want one. It is off until you turn it on.
- **Private by design.** The Flatpak has no network access, and GX52 never asks for root.

Next: [Getting started](getting-started.md) · [Profiles](profiles.md) ·
[Report how your X52 works](https://github.com/leinardi/gx52/issues)
