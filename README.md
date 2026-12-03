<p align="center">
  <img src="docs/logo.png" alt="mySelf" width="320">
</p>

<h1 align="center">mySelf Clicker</h1>

<p align="center">
  autoclicker for Minecraft on Linux, written in Rust.
</p>

<p align="center">
  <img src="docs/clicker.png" alt="Clicker tab" width="32%">
  <img src="docs/settings.png" alt="Settings tab" width="32%">
  <img src="docs/configs.png" alt="Configs tab" width="32%">
</p>

## What it does

When you hold left click it starts clicking for you.

It runs natively on Linux, including Wayland, and needs nothing installed inside the game.

## Features

**Clicking**
- **CPS**: set your average clicks per second with the − / + buttons, or click the number and type an exact value.
- **Normal pattern**: even press and release timing around your CPS.
- **Butterfly pattern**: quick double taps mixed in, like real butterfly clicking.
- **Randomize**: slow speed drift on three time scales, plus per-click jitter.
- **Exhaust**: occasional short runs of slower clicks, a bit more often while you're turning fast.

**Conditions**
- **Minecraft only**: clicks only while a Minecraft window is focused. Works on Lunar Client, OneClient, Prism Launcher, Badlion, Feather, Fabric and vanilla.
- **In game only**: stops automatically when a menu, inventory or chat is open.
- **Only with a weapon**: you can set the hotbar slots where you keep your sword or axe. The clicker tracks your selected slot from the 1–9 keys and the scroll wheel, and only clicks on a marked slot.

**Inventory**
- **Shift-click items**: hold shift and left click in a container to move items.

**Activation**
- A keybind on any keyboard key or mouse side button.
- **Toggle**, **Hold** or **Always** mode.
- A quick ON/OFF switch in the header.

**Configs**
- Save, load and delete named configs.
- Your current setup is saved automatically.
- Everything is stored in `~/.config/myselfclicker`.

**Interface**
- A clean dark GUI with a purple accent.
- An optional status bar showing the detected game, live CPS and the session click count (Settings → Interface).

## Requirements

- Linux, x86_64.
- Read access to `/dev/input` (the `input` group) and write access to `/dev/uinput`.
- KDE Plasma 6 for game detection on Wayland. Games running under XWayland are detected on any desktop.
- Rust 1.80 or newer to build.

## Building

```sh
git clone https://github.com/JustTierra/myself-clicker.git
cd myself-clicker
cargo build --release
```

The binary is `target/release/myselfclicker`.

## Setup

Give your user access to input devices once, then log out and back in:

```sh
sudo usermod -aG input $USER
```

If `/dev/uinput` isn't writable on your system, add a udev rule:

```sh
echo 'KERNEL=="uinput", GROUP="input", MODE="0660"' | sudo tee /etc/udev/rules.d/99-uinput.rules
sudo udevadm control --reload && sudo udevadm trigger
```

## Usage

1. Run `./target/release/myselfclicker`.
2. Set your CPS and pattern in the **Clicker** tab.
3. Optionally pick a keybind and mode in **Settings**.
4. Go into Minecraft and hold left click.

Closing the window releases your mouse immediately.

## Disclaimer

Autoclickers are against the rules on many Minecraft servers. Use it where it's allowed. You're responsible for how you use it.
