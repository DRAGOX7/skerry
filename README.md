<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/header.webp">
    <img src="docs/header-motion.webp" width="100%" alt="Skerry, a Dynamic Island for Windows: the island plays a song at the top of the picture and changes from the Black look to Neon, Pixel and Sticker, while the sea around a small rock changes colour with it">
  </picture>
</p>

<p align="center">
  A Dynamic Island for Windows. Music, timers, files, coding agents and your PC's notices,<br>
  in one small shape at the top of the screen.
</p>

<p align="center">
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0b0b0b?style=flat-square">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-0b0b0b?style=flat-square">
  <img alt="Version 2.0.0" src="https://img.shields.io/badge/version-2.0.0-0b0b0b?style=flat-square">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-0b0b0b?style=flat-square"></a>
  <img alt="No account, no tracking" src="https://img.shields.io/badge/account-none-0b0b0b?style=flat-square">
</p>

<p align="center">
  <img src="website/img/music.webp" width="820" alt="The open island playing a song called Low tide, with the cover, a lyric line, the controls, a calendar and the clock">
</p>

> A skerry is a small rocky island. The app installs as **Dynamic Island**: that's the name you'll see in Windows' list of apps.

## Contents

- [What it does](#what-it-does)
- [Thirteen looks](#thirteen-looks)
- [Install](#install)
- [Windhawk version](#windhawk-version)
- [Use it](#use-it)
- [Privacy](#privacy)
- [Build from source](#build-from-source)
- [Project layout](#project-layout)
- [Contributing](#contributing)
- [Acknowledgements](#acknowledgements)
- [License](#license)

## What it does

| | |
| --- | --- |
| **Music** | Cover, controls and live lyrics for whatever plays in Windows. A small visualizer moves to the beat, and lyrics can run on the closed island. |
| **Coding agents** | Claude Code and Codex sessions show what they're doing. Answer their questions, and allow or deny a step, from the island. |
| **Timers** | A timer, focus rounds, a stopwatch and alarms. Several at once; type one, like "Tea 5 min". |
| **Files** | Drag files onto the island to keep them for later, convert them, or send them to your phone over your own Wi‑Fi. |
| **Copies and installs** | Long file copies and installs show their progress and time left. |
| **Your PC** | Volume and brightness, the charger, a low battery alert, Bluetooth devices with their battery, keyboard language, Caps Lock, the internet dropping, and which app uses the camera or microphone. |
| **Widgets** | Weather, This PC, a camera mirror, Up next, university deadlines from Moodle, prayer times, Claude Code use and battery. |
| **Tools** | Quick search for apps, files and things you copied; translation; copy text from the screen; pick a colour; a teleprompter; to-dos with reminders. |
| **Gets out of the way** | Hides in full screen, fades over windows if you like, and stays out of screen sharing and screenshots. |

<p align="center">
  <img src="website/img/agents.png" width="49%" alt="Two coding agent sessions on the island, each with what it's doing and how long it has run">
  <img src="website/img/timers.png" width="49%" alt="Four timers running at once: tea, pasta, laundry and bread">
</p>
<p align="center">
  <img src="website/img/widgets.png" width="49%" alt="Widgets for the weather, university deadlines and a camera mirror">
  <img src="website/img/controls.png" width="49%" alt="Quick controls for Wi‑Fi, Bluetooth, the microphone, dark mode and more">
</p>

Every feature, with the details, is in the [README of version 1](DynamicIsland/README.md). Version 2 does the same, except for two things: it can't hold back Windows' own pop-ups by itself, and it doesn't show pictures of your own on the buttons for the looks.

## Thirteen looks

Plain black, or something to wear. Pick one in **Settings > Look**, then a colour, or let the colour follow the album cover.

| | |
| --- | --- |
| **Black**<br><img src="website/img/looks/black.webp" alt="The Black look"> | **Glass**: clear, so what is behind it shows through<br><img src="website/img/looks/glass.webp" alt="The Glass look"> |
| **Ink**: living ink that drips and reaches for your pointer<br><img src="website/img/looks/ink.webp" alt="The Ink look"> | **Sketch**: drawn in pencil; the strokes fan out on the beat<br><img src="website/img/looks/sketch.webp" alt="The Sketch look"> |
| **Spark**: a black suit with a red web and sparks on the beat<br><img src="website/img/looks/spark.webp" alt="The Spark look"> | **Suit**: red and navy fabric with a raised web<br><img src="website/img/looks/suit.webp" alt="The Suit look"> |
| **Colony**: dark armour; a thrown blade brings each message<br><img src="website/img/looks/colony.webp" alt="The Colony look"> | **Pixel**: a pixel city that follows the time of day; its windows light up with the music<br><img src="website/img/looks/pixel.webp" alt="The Pixel look"> |
| **Neon**: a sign of glass tubes on a brick wall; it flickers on when the island opens<br><img src="website/img/looks/neon.webp" alt="The Neon look"> | **Doodle**: ink on white paper, drawn again and again while music plays<br><img src="website/img/looks/doodle.webp" alt="The Doodle look"> |
| **Retro**: a cream window from an old desktop, with covers drawn in dots<br><img src="website/img/looks/retro.webp" alt="The Retro look"> | **Window**: a grey desktop window with a blue title bar and a level meter<br><img src="website/img/looks/window.webp" alt="The Window look"> |
| **Sticker**: pastel paper, with a cat that nods with the music<br><img src="website/img/looks/sticker.webp" alt="The Sticker look"> |  |

There's more to change: a notch or a floating pill, three sizes, seven clock faces, three visualizers, and which tabs and widgets you see, in what order.

## Install

Download **[DynamicIslandSetup-2.0.0.exe](https://github.com/DRAGOX7/skerry/releases/download/v2.0.0/DynamicIslandSetup-2.0.0.exe)** from the [latest release](https://github.com/DRAGOX7/skerry/releases/latest) and run it. You can also build one yourself (below).

- Windows 10 version 2004 or later, or Windows 11, 64‑bit. The download is 1.5 MB and needs nothing else.
- It installs for you alone, in `%LOCALAPPDATA%\Programs\Dynamic Island`, without asking for an administrator.
- A newer installer updates it and keeps your notes, to-dos and settings (`%LOCALAPPDATA%\Skerry`).
- Coming from version 1? Your things move over the first time version 2 starts. Version 1's own file stays as it was, so you can go back by installing [1.15.3](https://github.com/DRAGOX7/skerry/releases/tag/v1.15.3) again.
- Remove it in **Windows Settings > Apps**.
- The installer isn't signed, so Windows warns about an unknown publisher.

## Windhawk version

The island also comes as a mod for [Windhawk](https://windhawk.net), a free program that adds mods to Windows. It has the same pages and the same thirteen looks, and it starts with Neon.

<p align="center">
  <img src="windhawk/images/page/tour.gif" width="820" alt="The Windhawk version opens and shows its pages in different looks">
</p>

It's [waiting for review](https://github.com/ramensoftware/windhawk-mods/pull/9308), so you won't find it in Windhawk's list yet. Until then, you can add it by hand:

1. Install [Windhawk](https://windhawk.net) and open it.
2. Choose **Create a New Mod**.
3. Replace everything in the editor with the contents of [skerry-island.wh.cpp](windhawk/skerry-island.wh.cpp).
4. Choose **Compile Mod**.

Use the app or the mod, not both at once: they sit in the same place and listen to the same coding agents. In the mod, shortcuts can only be switched on or off, and Windows' own notification pop-ups stay.

## Use it

| To | Do |
| --- | --- |
| Open | Hover the island, click it, or press **Ctrl+Alt+I** |
| Search | **Ctrl+Alt+F** |
| Keep a file | Drag it onto the island |
| Change the volume | Mouse wheel over the island |
| Play or pause | Middle-click the island |
| Settings | Right-click the island |

Every key, click and wheel action can be changed in **Settings > Keys and mouse**.

## Privacy

- No account, no sign-in, no analytics.
- Notes, to-dos and settings stay on your PC.
- Only a few features go online, each to one service, and only when you use them:

| Feature | Service | What it sends |
| --- | --- | --- |
| Weather, and finding a city by name | [Open-Meteo](https://open-meteo.com) | The place |
| Lyrics | [LRCLIB](https://lrclib.net) | The song's title, artist and length |
| Translation | [MyMemory](https://mymemory.translated.net) | The text you translate |
| Web search | Your browser | What you typed, when you choose to search the web |

Prayer times are worked out on your PC. Coding agents talk to the island only on your own PC (`127.0.0.1`). Moodle deadlines and calendars come straight from the links you add.

## Build from source

You need Windows, [Git for Windows](https://git-scm.com), [Rust](https://rustup.rs) with the target `x86_64-pc-windows-gnullvm`, and the compiler that comes with [Windhawk](https://windhawk.net), which links the program.

```powershell
git clone https://github.com/DRAGOX7/skerry.git
cd skerry
rustup target add x86_64-pc-windows-gnullvm
pwsh setup\build-rust.ps1
```

That makes the installer (1.5 MB) in `dist\`. The version comes from `rust/Cargo.toml`.

Version 1 is still here too. It needs the [.NET 10 SDK](https://dotnet.microsoft.com/download): `pwsh setup\build.ps1` makes its installer.

See the website on your PC:

```powershell
python -m http.server 4178 --directory website
```

Then open http://localhost:4178.

## Project layout

| Folder | What it is |
| --- | --- |
| [rust](rust) | The app: version 2, in Rust |
| [DynamicIsland](DynamicIsland) | Version 1: C#, WPF, .NET 10 |
| [setup](setup) | The installer and uninstaller: one C# file, and a build script for each version |
| [windhawk](windhawk) | The Windhawk version: one C++ file, and the pictures for its page |
| [website](website) | The site: plain HTML, CSS and JavaScript, nothing to build |
| [docs](docs) | The logo |

## Contributing

Bug reports and ideas are welcome as issues. Please include:

- what you did, what you expected and what happened;
- your version of Skerry (Settings > About), your Windows version, display scaling and number of screens.

For a pull request, keep one change per request, and say how you checked it.

## Acknowledgements


- Not connected to Apple, Microsoft, Spotify or Anthropic. Their names and marks belong to them.

## License

[MIT](LICENSE). Use it, change it and share it, also in your own apps, as long as the copyright notice stays with the code.

The license covers this project's code, pictures and logo. Other names and marks shown here, such as app icons on the website, belong to their owners.
