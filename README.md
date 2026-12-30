# Edgeless

A small Windows tray app that makes games and apps borderless, by profile.

![Zones drawn over an ultrawide screen: a wide middle zone with a narrow one on each side](docs/zones-on-screen.png)

| Light | Dark |
| --- | --- |
| ![The main window in light mode](docs/main-light.png) | ![The main window in dark mode](docs/main-dark.png) |

![The Zones page with saved layouts](docs/zones.png)

*Pictures of the interface with made-up apps and screens.*

Edgeless removes a window's title bar and borders and puts it where you want it: the whole screen or an area you draw. It doesn't upscale or filter the picture.

## What it does

- **Profiles:** one per game or app, applied by themselves when it starts. Match by .exe, window title or a pattern.
- **New games:** Edgeless notices a game without a profile and asks about it.
- **Areas:** draw the spot on screen, snap to edges, hold Ctrl to keep the shape, and save areas to reuse.
- **Zones:** split your screens into zones, and maximizing a window fills its zone instead of the whole screen. Place zones anywhere, switch layouts with a shortcut, choose what each app does, and import layouts from FancyZones. Zones can have a mouse button of their own on the maximize button, and a profile can use a zone as its area. Off until you turn it on.
- **Clone mode:** shows a live copy of a window, for games that won't resize and for cutting off parts of the picture.
- **Per profile:** keep on top, mute in the background, hide the taskbar, keep the cursor inside, wait before applying, and more.
- **Between zones:** a profile can let its window move to any zone. It's borderless there with the profile's own settings, and opens in the zone it was in last.
- **Last zone:** apps in your list go back to the zone they were in when you open them again.
- **Pick another zone:** Ctrl + Win + Middle click shows your zones, and the borderless app you're using goes to the one you click. Made for games without a title bar. You can change the shortcut.
- **Shortcut:** Ctrl + Alt + B makes the window you're using borderless, or puts it back. You can change it.
- **Covers:** from your Steam library, the Steam store and, with your own free key, SteamGridDB.
- **Backups:** automatic copies, plus export and import.
- **Updates:** when a new version is out, the open window says so, with no pop-ups, and you update, put it off, skip it or turn the notices off. Installing automatically is optional and off by default.

## Install

1. Download `Edgeless-Setup.exe` from **Releases**.
2. Run it. It installs for your user only, with no administrator prompt.

The app isn't code-signed, so Windows may say "Windows protected your PC". Choose **More info**, then **Run anyway**. It needs Windows 10 or 11 with the WebView2 runtime, which Windows 11 includes.

## What it does and doesn't touch

- Nothing is loaded into other programs, and no process is ever opened. Windows are changed only with the ordinary calls that move and style them.
- No keyboard or mouse hooks. While zones are on, Windows tells Edgeless from outside when a window is moved or maximized, and Edgeless checks whether Shift, Escape, the Windows key or a mouse button is down. With zones off, neither happens, except that Edgeless looks where the mouse is while an app with "Show a title bar on hover" is open. Clone mode checks the mouse buttons too, over a copied window. When you drag a window by its slim title bar, Edgeless presses the mouse button once more on the window's own title bar, so Windows does the dragging. The shortcut for picking another zone sends Windows one key that means nothing (or a mouse movement of zero), so the zones can come to the front and the Start menu stays shut. It sends no other clicks or keys.
- Every change to a window is remembered, so it can be put back, even after a restart.
- Running as administrator is your choice and off by default. It's only needed for games that run as administrator themselves.
- No account and no telemetry. It goes online for covers (Steam, SteamGridDB), which you can turn off, and for updates (GitHub), which stops if you turn off update notices and automatic updates.
- A SteamGridDB key is stored encrypted for your Windows account.
- Settings live in `%APPDATA%\Edgeless`, with a small log of what zones did. It has program names in it, never window titles, and stays on your PC.

## Not yet tried on a real PC

Updating from inside the app, running as administrator through a real Windows prompt, muting, hiding the taskbar, putting a removed menu bar back, drawing zones on the screen itself, the pin over a cloned game, the area overlay across screens with different scales, and covers from Steam.

## Building

Built on Linux and cross-compiled. Needs mingw-w64, NSIS, Node, Rust, and the Rust library sources in the toolchain.

    ./build.sh

- `core/`: settings and profiles, sizes, spotting games, cover and update rules. No Windows needed.
- `sys/`: the Windows side.
- `zones/`: the zones part, with its own `core/` and `sys/`.
- `app/`: tray, windows, area overlay, backups, updates.
- `ui/`: the interface (Preact). `npm run dev` opens it in a browser with made-up data.

## Releasing a new version

1. Rewrite `ui/src/news.ts`, and raise the version in the `Cargo.toml` files, `app/tauri.conf.json` and `installer.nsi`.
2. Run `./build.sh`.
3. Publish a GitHub release tagged `vX.Y.Z` with `Edgeless-Setup.exe` attached under that exact name. Installed copies find it from there, and show the `- ` lines of its text as what's new.

## License

[MIT](LICENSE). Libraries, the typeface and the game list are listed with their licenses in [LICENSES.txt](LICENSES.txt).

Edgeless isn't affiliated with Valve, Steam, SteamGridDB or any other project with a similar name.
