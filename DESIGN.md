# Madar design

Status: approved 2026-11-25. Interface language is English, digits are 0-9.

## Purpose and feel
A tool opened many times a day for under two seconds. Precise and quiet: one wheel, eight fixed places, no decoration.
Signature: the eight-slot wheel and the eight-slot app icon are the same shape.

## App icon
`assets/madar.svg`, `assets/madar.ico`, drawn by `tools/make_icon.py`. Colors never follow the theme.

## Wheel (logical pixels at 96 DPI, scaled per monitor)
| Part | Value |
|---|---|
| Plate diameter | 340 |
| Slot outer / inner radius | 166 / 66 |
| Gap between slots | 8 at the outer edge, 8 at the inner edge (parallel sides) |
| Hub diameter | 116 |
| Icon | 22, Segoe Fluent Icons; icon and label centered as one block at radius 117, digit right of the icon |
| Label / digit | 13 / 12, Segoe UI Variable Text, regular |
| First slot | centered at 12 o'clock, then clockwise |

Mouse button: Back or Forward held 200 ms with the pointer at rest opens the wheel where it went down; a shorter tap is sent on to the window under the pointer. Moved past the drag distance while down it is a mark: the wheel stays hidden while the pointer keeps moving, shows after it rests 200 ms with the slot in its direction highlighted, and a release before that picks the first-page slot in the direction from the press (a folder opens on its page; within the drag distance nothing happens). An error from a marked action shows the wheel to tell it; its success never closes a wheel opened meanwhile. Ctrl + Middle opens at once. Pressing it while the wheel shows closes the wheel.
Sizes: Large as above, Medium 85%, Small 75%; icons, text and gaps follow. A choice waits for the next opening. The drag distance that presses a slot stays the same at every size.
Held keys count once. Only the arrows repeat, and on the Sound page the digits of Volume up and Volume down.
What lies under the pointer is highlighted as soon as a page shows, also when the pointer did not move.
Reorder: on My Apps, Tools, Sites and System an item pressed and moved past the drag distance follows the pointer round the wheel, and the others make room. Letting go saves the order. Over the hub it goes home, and letting go there, or Esc, changes nothing. `Add` and the free places are no targets. Off while an Edit window, a picker or a question of Settings is open.

Order: My Apps, Eclipse, Sites, Google, System, Win Settings (opens Windows Settings), Sound, Tools. A folder replaces the slots in place. Every page shows 8 places.
My Apps holds the programs the user made, Tools the user's tools. They work alike and a program can move between them. The Apps list of older versions stays in the settings file and shows nowhere.
With Show names off, every slot shows its icon alone, 32 and centered, without digit and label. The digits still work and the hub still names the slot.

With Colored icons on (off by default, beside Show names), the eight main-page icons take their own color: My Apps yellow, Eclipse white, Sites green, Google blue, System violet, Win Settings gray, Sound orange, Tools red; light themes use darker shades of the same hues. The Sound page colors its six fixed icons (Volume up green, Mute red, Volume down orange, Bluetooth blue, Play/Pause violet, Connect cyan) and System its built-in actions (Run cyan, Task Manager green, Restart Explorer yellow, Admin Terminal violet, Downloads blue, Shut down red, Restart PC orange, Screen off slate). Labels, digits, output devices, programs, sites and High Contrast keep the text color, and a highlighted slot's icon turns to the accent's text color.
Sound (the Sound page): Volume up, Mute (Unmute when muted), Volume down, Bluetooth, Play/Pause (sends the media Play/Pause key; the wheel stays open), Connect (auto-detects a paired Bluetooth headset by name; one press turns Bluetooth on if off, connects it, and makes it the default output while the hub shows Turning on..., Connecting..., Connected or Failed), then 2 places for the output devices by name, the current one with a check mark. With more than 2 devices: the current one, then `More`, which opens Windows sound settings. While the page shows, the devices and the volume are read again every second. Changing the volume or the device keeps the wheel open. The calls device is never changed.
A press on Volume up or down goes to the next of 0, 5, 10, 20, 30 up to 100%.
The mouse wheel changes the volume by 2% a notch anywhere on the Sound page, and over the Sound slot of the first page; raising it unmutes. On the Sound page Up and Down change the volume by 2%; Left, Right and Tab move. The hub shows `40%` or `Muted` under the slot's name, the full name of a device, or `No output device`.
A middle click on Sound at the top level sends Play/Pause without opening the page.
Bluetooth: one press turns it on or off and the wheel stays open; presses during the change and for 1 s after it are ignored. While it or the headset is at work, a dot circles the hub (see Rings). The hub shows `On`, `Off`, `Turning on...` or `Turning off...` under its name. With no radio, when refused, or with no change within 5 s, it opens Windows Bluetooth settings.
System starts with 8 built-in actions: Run, Task Manager, Restart Explorer, Admin Terminal, Downloads, Shut down, Restart PC, Screen off. Like a folder, it can be customized in Settings (remove, reorder, add custom programs or commands); when fewer than 8 items are present, the first free place shows `Add app`. Built-in actions keep their icons and confirmations, and custom items behave like My Apps. Restart Explorer closes the folder windows, so it waits for a second press, 1 to 4 s after the first; presses closer together count as one. The ring around the hub shows the time (see Rings). The hub shows `Folders will close. Press again`, then `Restarting Explorer...`, and the wheel closes once the desktop is back.
Admin Terminal: Windows Terminal with administrator rights. Windows asks first; a refusal only closes the wheel.
Screen off: the wheel closes and the screens turn off 1 s later. The PC keeps working; the mouse or a key turns them on.
Shut down and Restart PC wait for a second press like Restart Explorer. The hub shows `Shut down? Press again`, then `Shutting down...`; or `Restart the PC? Press again`, then `Restarting...`. Never forced, so a program with unsaved work can stop it.
Google: one press opens the results for the copied text in the default browser, or Google itself when there is none. Copied text that is an http/https address, or the path of an existing folder on a drive, opens as it is instead of being searched. Text the copying program excludes from others, longer than 300, or copied more than 2 minutes ago or before Madar started, counts as none. The clipboard is read once and never changed.
Hub text: `Close` at the root, `Back` inside a folder, the slot name while hovering. Labels wrap to two lines, then end with an ellipsis. Esc goes back to the root from a folder, and closes the wheel from the root.

## Rings
One place, the gap between the hub and the slots: radius 62, 4 thick, round ends, from the top clockwise. One meaning at a time, in this order.
| Ring | Drawing |
|---|---|
| Second press awaited (Shut down, Restart PC, Restart Explorer) | For the first 1 s, while a press does not count yet, it fills in the disabled color; then it turns to the accent, whole, and runs out until the question leaves the hub at 4 s. A press too soon starts it again |
| Bluetooth or the headset at work | accent dot, radius 3.6, once round in 900 ms, with a tail of 0.12 of a round at 40%. On success it runs round into a whole ring in 260 ms, which fades in 300 ms. On failure the hub shakes |
| Volume, on the Sound page and over the Sound slot of the first page | accent arc as long as the level; it follows a change in 140 ms, ease-out. Muted: disabled color at 60% (whole in High Contrast) |

## Site icons
A site slot draws the site's own icon like a program icon. Fetched once from the site (`apple-touch-icon`, then `icon`, then `/favicon.ico`, https only, 1 MB and 5 s at most) by a child process, saved as a 128 px PNG in `icons\<host>.png` beside the settings; the host is lowercase without `www.`. Fetched on adding a site, on a change of its host, and at start for a site with neither a PNG nor a `<host>.none` mark. Every saved change of the sites deletes the files no site uses. Opening the wheel never fetches.
Without an icon: the first letter or digit of the name, uppercase, in the label font, in the slot fill color on a disc of the text color, 22 or 32 across like an icon. A name with neither shows the globe.

## Item menu
A right click on an item in My Apps, Tools, Sites, or a custom item in System opens Edit, Replace from Start, Remove. Sites have Refresh icon in place of Replace from Start: it drops the saved icon and fetches it again, and the wheel stays open. Built-in System actions and nothing else on the wheel have a menu. It is drawn like the tray menu. While it is open the item stays highlighted and the keys belong to the menu; a click outside the menu and the wheel closes both, and Esc closes only the menu.
A choice closes the wheel and opens the Edit window, the Start menu picker, or the question of Remove, the same ones as in Settings. When that window closes, by OK or Cancel, the wheel opens again in the same place and on the same page, so several items can be changed in a row; not when a settings window shows. Settings itself stays hidden unless it was open or the change failed, and then shows the error. With one of its windows already open, that one comes to the front and nothing else happens.
Replace from Start takes the program's name and clears the arguments. Remove changes the list only.

## Slot states
| State | Drawing |
|---|---|
| Normal | slot color, text color |
| Hover or keyboard focus | accent color, on-accent text. The highlight travels the short way round from the last slot, lighting the slots it passes: 70 ms to a neighbour, 20 ms more per further slot |
| Pressed | accent color, 2 px inner outline in on-accent; the slot sinks to 0.97 about its middle over 60 ms while held |
| Dragged | accent color and the pressed outline, over the others, at the pointer's angle. The others move to their new places in 140 ms, ease-out; the digit is that of the place |
| Chosen (a program started, Eclipse, Screen off, Add app) | accent color, whole, while the rest fades; see Motion |
| Disabled | hub color, text at 60%, label `Not ready` in the hub on hover |
| First free place in My Apps, Tools, Sites, or System | `Add app` or `Add site`, opens Settings at that list |
| Other free places | slot color at 35% over the plate (80% in Aqua; in High Contrast a 1 px outline in its disabled text color), no text, no hover, skipped by the keyboard |
| Error | message in the hub for 4 s, wheel stays open; the hub shakes sideways once (5 px, three swings, 280 ms). `Not ready` shakes too |

## Themes
Hex without `#`. Default Midnight. Windows High Contrast overrides every theme.

| Theme | Hub and plate | Slot | Text | Accent | On accent |
|---|---|---|---|---|---|
| Space Gray | 1B1B1E | 2F2F33 | F2F2F4 | D6D6DB | 1B1B1E |
| Midnight | 0F151C | 1E2C38 | EAF2F8 | 7CC4F0 | 0B1A26 |
| Ember | 1B100B | 40211A | FBEDE6 | FF9A6B | 2A0F05 |
| Grape | 150F22 | 33234F | F2ECFB | C7A6FF | 1E0F38 |
| Solar | 1B140A | 47341A | FBF3E2 | F4C04E | 2A1C04 |
| Meadow | 0B1A14 | 1D4034 | E8F5EE | 7FDDB0 | 06251A |
| Aqua | FAFCFF | E6EAF0 | 17202E | 0A66C2 | FFFFFF |
| Porcelain | EEF2F5 | CFD9E2 | 1C2833 | 2F5D7C | FFFFFF |

Slots are shaded from top left to bottom right across the wheel: dark themes from the slot color to 45% of it over the plate, light themes from 65% of it over the plate to the slot color. The hub is shaded the same way: dark themes from the plate to 65% of it over black, light themes from half white to the plate. A 1 px rim at the plate's edge, accent at 25% over the plate. Accent and disabled fills stay flat, and High Contrast has none of this.

Colored program icons get a neutral base behind them when their contrast with the slot is below 3:1.

## Motion
Opening, keyboard and mouse: opacity and 0.96 to 1 scale over 120 ms, ease-out. The highlight travels between slots (see Slot states), and the hub text crossfades to the new name over 90 ms. Another page: its slots spread both ways from the slot that opened it, each fading in and growing from 0.9 to 1 over 90 ms, 17.5 ms apart, 160 ms in all; Back closes in on that slot, from across the wheel. Closing by Esc, Backspace or the hub: 75 ms fade. After a chosen action is done (a program started, Eclipse, Screen off, Add app): the rest fades in the same 75 ms and the chosen slot after it, gone at 160 ms; the action never waits for this. In both the keys and clicks are released at once, and opening again cancels it. Other closings (an outside click, pausing): none. Frames follow the refresh of the screen (DWM), and none are drawn while nothing moves; Eclipse the same. Motion runs also with Windows' animations off (owner decision 2026-12-21).

## Welcome window
Only when Madar starts without a settings file. Title `Welcome to Madar`, 420 x 210, on the screen of the pointer, in the theme like Settings. Two lines: how to open the wheel (the shortcut, then Back), and that Settings, from the tray icon's menu, adds programs and sites. One button, OK (default); Enter, Esc or closing do the same. The settings file is then written, so it never shows again.

## Settings window
Native controls, 480 x 560, resizable. This window, Add, Edit and the Start menu picker take the theme's colors, title bar included, and change with it at once: window and labels on the plate color, controls in the slot color with a border of text at 50% over it, focus, the default button, checks and chosen rows in the accent. Focus is never shown by color alone on buttons and boxes: the border grows from 1 device pixel to 2 px. The menu of Move to..., message boxes and the Browse window stay Windows' own. One column, labels left, controls right, 16 px margin, 36 px rows. On a screen too short for it, the window is as tall as the screen and scrolls: wheel, touch, bar, Page Up and Down, Home and End, and the focused control is brought into view.
Order: Shortcut, Mouse button, Theme, Size, Start with Windows, Show names, then a switch (My Apps, Tools, Sites, System) over one list. Buttons: Add, Add from Start, Edit, Remove, Move up, Move down, Move to... The last opens a menu with the other program list; it is off for Sites and when that list is full. On System, Move to... is replaced by Add system action (menu of the 8 built-ins, existing ones grayed) and Reset defaults (restores the 8 defaults after confirmation); Edit is enabled for custom items only.
Add site starts at Address, and Name follows it until the user writes another: `mail.google.com` gives `Google Mail`. An existing name is never replaced.
Changes save at once. An error appears under its control. Every control is reachable with Tab and has an access key.

## Tray menu
Open wheel, Settings, Pause (Resume when paused), Theme, Check for updates, separator, Exit. Check for updates opens the latest GitHub release in the default browser. Theme opens the 8 themes; a choice saves at once and the wheel shows it when it next opens. The Theme box in an open Settings window follows.
A Windows menu drawn in the theme's colors: plate color, 34 px rows, round corners, an icon and 14 px text per row, the chosen row an accent fill with round corners as in the wheel. A row of Theme shows a disc of that theme's slot color around its accent, and a check mark at the current one. No motion.

## Settings file
Settings live in `%APPDATA%\Madar\config.json`, or in `config.json` next to `madar.exe` when that file already exists (portable mode, with `icons\` beside it). `MADAR_DIR` overrides both for tests. Missing keys take their default (omitting `system` keeps the 8 built-in actions), and saves write atomically via a temp file.
