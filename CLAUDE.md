# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Dysterm is a terminal emulator in Rust with its own renderer. `README.md` says what it does for a user.

## Commands

```sh
cargo run                                        # open the window
cargo test                                       # unit tests
cargo test glitch::                              # one module; add a test name for one test
cargo clippy --all-targets -- -D warnings        # CI fails on any warning
cargo fmt

# Look at a change without opening a window. Read the PNG.
cargo run -- --config /dev/null --snapshot /tmp/a.png -e bash docs/demo.sh
#   --level 9 --snapshot-uptime 44   with faults showing
#   --snapshot-panel                 with the service panel open
cargo run --example frame_cost                   # GPU time per frame

tests/window.sh target/debug/dysterm [shots/]    # real keyboard and mouse, on Xvfb :97
tests/wayland.sh target/debug/dysterm            # headless Wayland, and OpenGL
packaging/build.sh                               # .deb and .rpm into dist/
packaging/repository.sh dist site URL            # signed apt and dnf repository, with a key in GNUPGHOME
docker run --rm -v "$PWD:/src:ro" fedora:45 bash /src/tests/repository.sh /src/site   # install from it
```

Both window scripts make their own display and never touch the one you are using. They list the tools they need at the top; a `debian:trixie` container is the easy way to have them.

## How a frame is made

```
session.rs   pty + alacritty_terminal grid, one per tab; events come back as app::Wake
scene.rs     grid + furniture -> Vec<Quad>, only when something changed (App::dirty)
render/      quads -> picture -> afterglow -> halo -> console.wgsl -> screen
```

- `picture` is the flat terminal, drawn larger than the window when the glass is curved on a low-density screen (`Renderer::supersample`). **Quads are in picture pixels: window pixels times `supersample`.** `Layout` is in window pixels.
- `console.wgsl` draws everything physical (concrete, tape, bezel, glass, scanlines, light faults) with no textures. It runs every animated frame; the quads do not.
- `Layout::through_glass` in `layout.rs` and the curve in `console.wgsl` are **the same formula written twice**. Change one without the other and clicks land on the wrong cell; `tests/window.sh` clicks through the glass to check.
- `glitch.rs` decides what is failing now. It is a pure function of seed, time and level, so a snapshot repeats exactly.
- `app.rs` sleeps between frames: `next_frame` says when the next is due. A still window with nothing changing must cost nothing.
- Everything that touches the display is dropped in `App::exiting`. Later than that is a segfault on Wayland.

## The rules of the style

These are what the program is, not preferences:

- **Faults never move, corrupt or hide terminal text.** `glitch::Label` has no variant for the grid, on purpose. Faults on the glass may only add or remove light.
- **Everything restores exactly.** A fault is a value with an expiry; what it damages is never edited.
- **One dial, 1 to 10**, scales strength, frequency and duration together. Default 4.
- **Still means still.** `signal.still`, or the desktop's reduced-motion setting, stops all of it, including blinking.
- Red means stop. It is only for the alarm (the bell) and for programs that print red.
- Colours come from `palette.rs`. The tube must never tint text to one hue.

## Conventions

- `packaging/dysterm.toml` is both the example and the defaults; a test compares it with `Config::default()`. A new setting goes in both, and in `panel.rs` if it can be turned live.
- A new option has to be in `packaging/dysterm.1`; a test checks.
- The window libraries are opened at run time, so no tool can find them in the binary. A new one has to be added to the `.deb` **and** `.rpm` lists in `Cargo.toml` and to `tests/installed.sh`.
- The minimum Rust is 1.85, which holds back some crates (wgpu 26). Check before raising one.
- Dysterm is GPL-3.0-only. A new crate has to have a licence that allows that.
- Don't translate or copy code from cool-retro-term. Dysterm is in its spirit but is written from scratch, and the README says so.

## Releasing

Set the version in `Cargo.toml`, build once so `Cargo.lock` follows, commit, then push a tag `vX.Y.Z` that matches it. The pipeline builds both packages on an old glibc, makes the apt and dnf repository, installs both ways on six distributions, publishes the release, then replaces the `gh-pages` branch with the repository, which GitHub Pages serves. If anything before that fails, nothing is published.

The repository is signed with the `REPOSITORY_KEY` secret, which must be the key in `packaging/repository.asc`: a release stops if it is not, since a new key would stop every installed copy from updating. Other pushes sign with a throwaway key, so `packaging/repository.sh` and `tests/repository.sh` run every time.
