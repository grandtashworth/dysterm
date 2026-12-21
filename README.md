# Dysterm

A terminal emulator drawn as a console still running in a building nobody
maintains: a curved phosphor tube behind a steel bezel, bolted into concrete,
under hazard tape. Written in Rust.

![Dysterm showing a git status, box drawing and its colours](docs/console.jpg)

One dial sets how far gone the machine is, from **1, Clean Signal** to **10, The
Oracle Answers Anyway**. As it climbs, labels corrupt, light tears across the
glass and the status line drops out.

![The same screen at level 9, with bands of light across it](docs/faults.jpg)

**Your text is never touched.** Faults reach only the housing, its labels and the
light on the glass. No character in the terminal is moved, changed or hidden, and
everything that breaks goes back exactly as it was. If your desktop asks for
reduced motion, Dysterm holds still.

It is in the spirit of [cool-retro-term](https://github.com/Swordfish90/cool-retro-term),
but it is its own program and shares no code with it.

## Install

There is a signed package repository for 64-bit Intel and AMD machines. Add it once,
and Dysterm updates with the rest of the system.

```sh
# Debian 12+, Ubuntu 24.04+
sudo wget -qO /etc/apt/sources.list.d/dysterm.sources https://grandtashworth.github.io/dysterm/dysterm.sources
sudo apt update && sudo apt install dysterm

# Fedora
sudo curl -fsSLo /etc/yum.repos.d/dysterm.repo https://grandtashworth.github.io/dysterm/dysterm.repo
sudo dnf install dysterm
```

The key it is signed with is [`packaging/repository.asc`](packaging/repository.asc),
fingerprint `3EAE FD3D 75E6 48D9 4BCD 0E57 A115 D726 212F 1A83`. The packages are also
on the [releases page](https://github.com/grandtashworth/dysterm/releases), to install
by hand with `sudo apt install ./dysterm_*_amd64.deb` or `sudo dnf install ./dysterm-*.x86_64.rpm`.

It needs a graphics driver with Vulkan or OpenGL. Without a graphics card it still
runs, with slower animation.

## Use

```sh
dysterm                       # your shell
dysterm -e htop               # something else
dysterm --edit notes.md       # Neovim or Vim, in Dysterm's colours
dysterm --level 8             # further gone
dysterm --still               # no motion at all
```

| Keys | |
|---|---|
| `Ctrl+Shift+Up` / `Down` | Turn the dial |
| `Ctrl+Shift+P` | Service panel: every effect, live. `S` in it saves |
| `Ctrl+Shift+S` | Hold still |
| `Ctrl+Shift+C` / `V` | Copy, paste |
| `Ctrl+Shift+T` / `W` | New tab, close tab |
| `Ctrl+PgUp` / `PgDn`, `Alt+1`–`9` | Change tab |
| `Ctrl+Shift+N` / `Q` | New window, quit |
| `Ctrl+=` / `-` / `0` | Type size |
| `Shift+PgUp` / `PgDn` / `Home` / `End` | Scroll |
| `F11` | Full screen |

Double click selects a word, triple click a line, `Alt`+drag a block. Hold `Shift`
to select while a program has the mouse. `Ctrl`+click opens a link.

Settings are in `~/.config/dysterm/dysterm.toml`, and open windows follow the file
as you save it. `dysterm --print-config` prints a commented one to start from.
`man dysterm` has the rest.

## Build

Needs Rust 1.85 or later and nothing else.

```sh
cargo run --release
```

`packaging/build.sh` makes both packages. [The pipeline](.github/workflows/build.yml)
does the same for every push, installs them on Debian, Ubuntu and Fedora, and
publishes a release for every `v*` tag.

## Licence

Copyright 2026 Grandt Ashworth. Dysterm is free software under the
[GNU General Public License, version 3](LICENSE), and comes with no warranty.

The fonts inside it are under the [SIL Open Font License](assets/fonts): IBM Plex
Mono, VT323 and Noto Sans Runic. The libraries it is built with keep their own
licences, which the packages include.
