# Dysterm 0.1.0: how it was built

19 December 2026

Dysterm is a terminal emulator that looks like a console still running in a
building nobody maintains. This is a record of what was made, why it is the way
it is, what was checked, and what was left out. [README](../README.md) is the
guide for using it, and [CLAUDE.md](../CLAUDE.md) for changing it.

## What was asked for

A new terminal in the Dystopia style: like cool-retro-term, but not a clone of
it. Written in Rust, on GitHub, with a pipeline that produces an apt package and
an rpm package.

It began as an idea for a Vim-based editor. It became a terminal that hosts your
own Vim instead: `dysterm --edit` opens Neovim or Vim in matching colours.

## What was made

- **The terminal.** About 5,600 lines of Rust and 350 of shader code. Tabs, true
  colour, mouse reporting, scrollback, clickable links, input methods, and
  settings that apply as you save them. X11 and Wayland, Vulkan and OpenGL.
- **The look.** Concrete, hazard tape, steel, curved glass and phosphor, all
  computed in one shader with no image files.
- **The dial.** One control from 1 to 10 sets how often and how badly the
  machine fails.
- **The pipeline.** It checks every push, builds both packages, installs them on
  six distributions, and publishes a release for each version tag.

## Decisions worth knowing

| Decision | Why |
|---|---|
| Faults cannot reach the text | A terminal that garbles output is a toy. The fault engine has no way to name the text grid, so this does not depend on anyone remembering it. |
| Terminal behaviour comes from `alacritty_terminal` | Escape codes are decades of detail, already done well. The work went into what is new here. |
| Several colours at once | Tinting the whole tube one colour would lose syntax highlighting, and the difference between a warning and an error. |
| Packages are built on an old system | A program runs on systems as new as the one it was built on, or newer. Building on glibc 2.31 covers all six. |
| Rust 1.85 | It is what Debian 13 ships. It holds the graphics library at wgpu 26. |
| GPL 3 | The owner's choice. |

## What was checked

- 58 unit tests.
- 22 checks on the real window, driven by a keyboard and mouse on a virtual
  display: typing, resizing, tabs, selection through the curved glass, the
  clipboard, Vim with the mouse, the service panel, and live settings.
- Opening and closing on Wayland, and through OpenGL.
- Random and deliberately hostile output, in windows down to 16 pixels square.
- Installing, drawing, opening a window and removing, on Debian 12 and 13,
  Ubuntu 24.04 and 26.04, and Fedora 44 and 45.

| Measured | Result |
|---|---|
| One frame, Intel Iris Xe, 1920x1080 | about 3 ms |
| Printing 2 million lines | 0.74 s |
| Idle with no graphics card, animating | about 60% of one core |
| Idle with no graphics card, held still | about 1% of one core |
| Package size | about 4 MB |

## What testing caught

- **A crash on leaving, on Wayland only.** The connection closed before the
  window let go of it. Everything worked until you quit.
- **Double click between two words took both.** The library's word rule does that
  on a space. Dysterm now takes only the gap.
- **No graphics card meant four and a half cores of work.** Animation now slows
  down when the processor is doing the drawing.
- **The packaging tools did not build** on the Rust version one of them claims to
  support. They now get a newer one of their own.

## What it does not do

- No window has been opened on a physical desktop in testing, only on virtual
  displays. Drawing was checked on a real graphics chip, off screen.
- Packages are for 64-bit Intel and AMD only.
- Packages do not update themselves. They come from the releases page, not from
  an apt or dnf repository.
- No split panes, search in the scrollback, inline images or font ligatures.

## If it is picked up again

An apt and dnf repository on GitHub Pages would bring new versions with the
system's own updates. It needs a signing key that someone has to keep safe, so it
waits until there are regular releases. ARM packages would be the next step after
that.
