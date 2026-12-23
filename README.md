<p align="center"><img src="assets/banner.svg" alt="Madar: eight places at your pointer. Developer: Ali Alhumedi" width="100%"></p>

<p align="center">
<a href="https://github.com/alimwork85-web/Madar/releases/latest"><img src="https://img.shields.io/github/v/release/alimwork85-web/Madar?color=7CC4F0&labelColor=0F151C" alt="Latest release"></a>
<a href="https://github.com/alimwork85-web/Madar/releases"><img src="https://img.shields.io/github/downloads/alimwork85-web/Madar/total?color=FF9A6B&labelColor=1B100B" alt="Downloads"></a>
<img src="https://img.shields.io/badge/Windows-11-C7A6FF?labelColor=150F22" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-F4C04E?labelColor=1B140A" alt="Rust 2024">
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-7FDDB0?labelColor=0B1A14" alt="MIT license"></a>
</p>

Madar shows a wheel of eight places at the mouse pointer: your programs, your sites, a Google search of the copied text,
system commands, volume and Bluetooth, and a switch between dark and light Windows. It is one EXE and needs no account. Its only network calls fetch the icons of your sites, from the sites themselves.

Developer: Ali Alhumedi.

<h2><img src="assets/titles/video.svg" alt="See it move"></h2>

<a href="https://x.com/AlhumediA/status/2135229634358984731"><img src="assets/demo.webp" alt="Madar 0.7.0: the wheel opens at the pointer, colored icons, Eclipse turning Windows from dark to light, a copied word opened in Google, the pages and the themes" width="100%"></a>

The picture opens the full video on X. Eclipse is slowed down in it; in the app it takes about 1.5 s.

<h2><img src="assets/titles/themes.svg" alt="Eight themes"></h2>

![The wheel in each theme: Space Gray, Midnight, Ember, Grape, Solar, Meadow, Aqua and Porcelain, with Colored icons on](assets/themes.png)

<h2><img src="assets/titles/download.svg" alt="Download"></h2>

Take `Madar-v0.8.0-windows-x64.exe` from the [latest release](https://github.com/alimwork85-web/Madar/releases/latest) and run it.
There is no installer. The EXE is not signed yet ([Code signing policy](#code-signing-policy)), so SmartScreen may warn: More info, then Run anyway.
A `.sha256` file next to it holds its checksum.

The interface is in English.

The first start shows Welcome to Madar once: how to open the wheel, and where to add your programs and sites.

<h2><img src="assets/titles/opening.svg" alt="Opening the wheel"></h2>

- Press Ctrl+Space. This is the default; Settings can change it.
- Hold the mouse button chosen in Settings: Back (the default), Forward or Ctrl + Middle. None turns it off.
  Back and Forward open the wheel once the button has been down 0.2 s with the pointer at rest.
  A shorter tap reaches the window under the pointer as usual, so the browser still goes back.
  Ctrl + Middle opens the wheel at once.
- Click the tray icon. A right click shows its menu: Open wheel, Settings, Pause, Theme, Check for updates, Exit.
  Check for updates opens the latest release in your browser; Madar itself checks nothing.
- Start madar.exe again. A copy that is already running shows its wheel and the new one exits.

<h2><img src="assets/titles/using.svg" alt="Using it"></h2>

- Click a slot to open it. Click outside the wheel to close it.
- Hold the summon button and drag, then release on a slot.
- With Back or Forward, a quick flick needs no wheel at all: press, move toward a slot of the first page and let go
  before resting. Google and Win Settings run at once; a folder such as My Apps opens on its own page.
  Resting while the button is down shows the wheel with that slot highlighted. Letting go where you pressed does nothing.
- A digit opens the slot with that number. The number pad works too.
- Drag an item of My Apps, Tools, Sites or System round the wheel to give it another place. Esc, or letting go over the hub, leaves it where it was.
- Arrows, Tab and Shift+Tab move between slots. On the Sound page Up and Down change the volume instead.
- Enter opens the highlighted slot. With none highlighted it works like Backspace.
- Backspace goes back from a folder, and closes the wheel at the top level.
- Esc goes back to the first page, and closes the wheel from there. Clicking the hub works like Backspace.
- Right-click an item in My Apps, Tools, Sites, or a custom item in System for its menu: Edit, Replace from Start, Remove.
  Replace from Start puts another Start menu program in the same place and is not shown for sites.
  A site has Refresh icon instead, which fetches its icon again.
  Remove asks first and takes the item off the wheel only; the program and its files stay.
  Afterwards the wheel opens again on the same page, ready for the next item.

The hub shows Close at the top level and Back inside a folder. A highlighted slot shows its name there.
On the Sound page the hub shows the level as well, under the slot's name.

<h2><img src="assets/titles/places.svg" alt="Places"></h2>

Every page has eight places. At the top level, clockwise from the top:

| Place | What it holds |
|---|---|
| My Apps | The programs you made, up to 8 |
| Eclipse | The switch between dark and light Windows |
| Sites | Your web links, up to 8 |
| Google | Google, or the results for the copied text |
| System | Run, Task Manager, Restart Explorer, Admin Terminal, Downloads, Shut down, Restart PC, Screen off |
| Win Settings | Opens Settings in Windows |
| Sound | Volume, mute, Bluetooth, Play/Pause, headset connect and the output devices |
| Tools | Your tools, up to 8 |

While a list is not full, its next free place reads Add app or Add site and opens Settings at that list.
All other free places stay empty and the keyboard skips them.

![Three pages of the wheel: My Apps with program icons, Sites with their own icons, and Sound](assets/pages.png)

### Site icons

Each site shows its own icon, fetched from the site itself: the icon its page names (`apple-touch-icon` first), else `/favicon.ico`.
Madar fetches it once, when the site is added or its address moves to another host, and at start for a site that has none yet.
Opening the wheel never touches the network. Only https is used, a page or image over 1 MB is not read, and each request gives up after 5 s.
The download is decoded in a short child process and only a 128 px PNG is kept, in `icons` next to the settings file,
named after the host (`youtube.com.png`), so sites on one host share it. Icons that no site uses any more are deleted.
Until it has an icon, a site shows the first letter of its name on a disc. A site that did not answer (offline, or on an
internal network) is tried again at the next start; one that answered without an icon is not. Refresh icon in the site's menu
tries again.

<h2><img src="assets/titles/system.svg" alt="System"></h2>

System opens a page of its own. By default, clockwise from the top: Run, Task Manager, Restart Explorer, Admin Terminal,
Downloads, Shut down, Restart PC, Screen off. You can customize System in Settings (remove, reorder, add custom programs or commands,
restore defaults, or add back any built-in action).

Restart Explorer closes the folder windows, so it waits for a second press, 1 to 4 s after the first;
presses closer together count as one. The hub asks for it: Folders will close. Press again.
A ring around the hub fills until a press counts, then runs out with the time left.
It then shows Restarting Explorer... and the wheel closes once the desktop is back.
Shut down and Restart PC wait for a second press in the same way. They are never forced,
so a program with unsaved work can stop them.

Admin Terminal opens Windows Terminal with administrator rights. Windows asks first, and refusing only closes the wheel.
Downloads opens the Downloads folder.
Screen off closes the wheel and turns the screens off 1 s later. The PC keeps working;
the mouse or a key turns them on. Whether Windows then asks to sign in is a Windows setting.

<h2><img src="assets/titles/eclipse.svg" alt="Eclipse"></h2>

![The Eclipse switch: the moon in dark mode, the eclipse halfway, the sun in light mode](assets/eclipse.png)

Eclipse opens a glass switch in the middle of the screen. A click moves the moon across the sun, and at the moment of the full
eclipse Windows changes between dark and light, apps and taskbar together. Dragging the thumb moves the eclipse by hand,
and letting go takes it to the nearer side. Space and Enter work like a click, and Esc or a right click closes it.
Clicking elsewhere closes it too, and a change already under way still happens.

The desktop wallpaper stays as it is. To change it too, put the paths of two pictures in the settings file, as
`dark_wallpaper` and `light_wallpaper`.

<h2><img src="assets/titles/google.svg" alt="Google"></h2>

One press opens the results for the copied text in the default browser, or Google itself when there is none.
Copied text that is an http/https address, or the path of an existing folder on a drive, opens as it is instead of being searched.
The copied text goes to Google through the browser; Madar itself never sends it.

Text counts as none when the program that copied it excludes it from others, when it is longer than 300 characters,
when it was copied more than 2 minutes ago, or when it was copied before Madar started. The clipboard is read and never changed.

<h2><img src="assets/titles/sound.svg" alt="Sound"></h2>

Sound opens a page of its own. Clockwise from the top: Volume up, Mute (Unmute while muted), Volume down,
Bluetooth, Play/Pause, Connect (your paired Bluetooth headset by name), then the output devices by name, the one in use with a check mark.
Only connected devices are listed. The devices and the volume are read again every second while the page shows.
A Bluetooth device that is paired but not connected is not listed. With more than 2 devices the page shows the one in use, then More, which opens the sound page of Windows Settings.

A press on Volume up or Volume down goes to the next of 0, 5, 10, 20, 30 up to 100%.
The mouse wheel changes the volume by 2% a notch anywhere on the page,
and over the Sound slot at the top level. Up and Down change the volume by 2%. On the page Left, Right, Tab and Shift+Tab move between slots.
The wheel stays open after a change. Raising the volume unmutes.
A middle click on Sound at the top level sends Play/Pause without opening the page.

The hub shows the level as a percentage, or Muted, or No output device, under the name of the highlighted slot. A highlighted device shows its name instead.
A ring around the hub shows the level too, also over the Sound slot at the top level, and dims while muted.
While Bluetooth or the headset connects, a dot circles the hub; it closes into a ring once connected.

Bluetooth: one press turns it on or off, the wheel stays open and the hub shows the state.
With no radio, when refused, or with no change within 5 s it opens the Windows Bluetooth settings.

Connect: auto-detects your paired Bluetooth headset and shows its name. One press turns Bluetooth on if it is off,
connects the headset, and makes it the default output while the hub shows Turning on..., Connecting..., Connected or Failed.

Choosing a device makes it the Windows default output. The default for calls is not changed.
Windows documents no call for this, so Madar uses an undocumented one in a short child process, reads the default back,
and opens the sound page of Windows Settings when the change did not happen.
The interface layout comes from com-policy-config by sidit77, under the MIT licence.

<h2><img src="assets/titles/settings.svg" alt="Settings"></h2>

The Settings window changes the shortcut, the mouse button, the theme, the size, starting with Windows, Show names, Colored icons and the lists.

- Start with Windows follows Task Manager: an entry turned off there shows as off here. If the EXE was moved,
  running it once from its new place corrects the entry.
- A theme is picked by name from 8 themes, here or under Theme in the tray menu. Midnight is the default.
  The settings windows, the tray menu and the menu of an item take its colors too.
- Size is how large the wheel is: Large (the default), Medium (85%) or Small (75%). The next opening uses it.
- Show names off draws each slot as its icon alone, without label or digit. The digits still work.
- Colored icons (off by default) gives each icon on the main page, the Sound page and the built-in System actions its own color, with darker shades on the light themes.
- One list shows at a time: My Apps, Tools, Sites or System.
- Add asks for a name, a program path and optional arguments, or for a site a name, an http or https
  address and an optional browser. Browse picks the file; the Start menu button,
  for programs only, fills the path. Both fill an empty name, and so does the address of a site.
- Add from Start shows the Start menu program list with a search box, Store apps included.
- Buttons: Add, Add from Start, Edit, Remove, Move up, Move down, and Move to... Dragging on the wheel changes the order too.
- Move to... moves a program between My Apps and Tools.
- Add from Start is off for Sites. Move to... is off for Sites and when the other list is full.
- On System, Move to... is replaced by Add system action (adds back any of the 8 built-ins) and Reset defaults.
  Built-in actions can be removed or reordered, while custom items can also be edited.
- Each list holds at most 8 items. Changes save at once; a failing control shows its error underneath.

<h2><img src="assets/titles/file.svg" alt="The settings file"></h2>

Settings live in `%APPDATA%\Madar\config.json`, or in `config.json` next to `madar.exe` when that file already exists (portable mode,
with `icons` alongside it). Programs of the Apps list, which the wheel stopped showing in 0.6, stay in the file under `apps`; move them to `my_apps` or `tools` there to use them.
A key that is missing keeps its default, so a file from an earlier version still loads.
If the file cannot be read, Madar starts with defaults and shows a warning.
The first change then asks before replacing it, and keeps a copy next to it.
A save that fails leaves the previous file in place.
The `MADAR_DIR` environment variable points Madar at another folder, for tests.

<h2><img src="assets/titles/measured.svg" alt="Measured"></h2>

![Start the program: 35 ms. Show the wheel: 6 ms. Medians of 15 runs.](assets/performance.svg)

Idle in the tray, version 0.7.0 used 13 MB of private memory and no measurable CPU time over 40 s. The EXE is 0.87 MB.

<h2><img src="assets/titles/building.svg" alt="Building"></h2>

Rust stable with the MSVC toolchain, then:

    cargo build --release

The result is `target\release\madar.exe`. There are two direct dependencies: `serde_json` and `windows`.
The program needs no account and has no updater: Check for updates only opens the releases page. Its only network calls fetch site icons, as described under Site icons.

<h2 id="code-signing-policy"><img src="assets/titles/signing.svg" alt="Code signing policy"></h2>

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).
The project has applied; until signing starts, the EXE is not signed.

Only the EXE built from this repository by its [release workflow](.github/workflows/release.yml) is signed, and each
signing is approved by hand.

| Role | Members |
|---|---|
| Committers and reviewers | [Ali Alhumedi](https://github.com/alimwork85-web) |
| Approvers | [Ali Alhumedi](https://github.com/alimwork85-web) |

Privacy: this program will not transfer any information to other networked systems unless specifically requested by the user
or the person installing or operating it. Its only network calls fetch the icons of the sites the user added, as described
under Site icons.

<h2><img src="assets/titles/license.svg" alt="License"></h2>

MIT, see [LICENSE](LICENSE). © 2026 Ali Alhumedi. [THIRD-PARTY.txt](THIRD-PARTY.txt) holds the notice of com-policy-config.
