# Tuns — A Music Player Rebuilt in Rust

A macOS music player rebuilt in Rust. Tuns connects to Apple Music and turns the colors of each album into an animated landscape. Move from your library to Now Playing, switch styles, or scrub through a song with smooth, continuous transitions.

![Tuns playing Another Day in Pixel mode, with a golden sky reflected on a lake](https://cdn.jsdelivr.net/gh/Haoskyfog/Tuns-A-Music-Player-Rebuilt-in-Rust@main/docs/pixel.jpg)

## Two ways to play

**Pixel** pairs a moving landscape with a large countdown and lyrics that appear character by character. The scene follows the artwork, or you can choose one of five moods.

**Frosted** puts the album cover beside scrolling lyrics. The current line comes into focus as the surrounding lines fade. Press **S** to switch styles while the song keeps playing.

![Tuns in Frosted mode showing BRÍET’s Hann Er Ekki Þú with synchronized Icelandic lyrics](https://cdn.jsdelivr.net/gh/Haoskyfog/Tuns-A-Music-Player-Rebuilt-in-Rust@main/docs/frosted.jpg)

## Run on macOS

Install a recent stable Rust toolchain with [rustup](https://rustup.rs/) and the Xcode Command Line Tools.

```sh
git clone https://github.com/Haoskyfog/Tuns-A-Music-Player-Rebuilt-in-Rust.git
cd Tuns-A-Music-Player-Rebuilt-in-Rust
cargo run --release --locked
```

Open Music and connect from Tuns. Allow macOS Automation access when prompted so Tuns can read your library and control playback. Music handles audio playback. The player interface is currently in Chinese.

To explore the interface with sample data and no Music connection, run `cargo run --release --locked -- --demo`. To build a standalone app, run `sh scripts/bundle.sh` and open `dist/Tuns.app`.

## Controls

| Key | Action |
| --- | --- |
| Space | Play or pause |
| ← / → | Seek by five seconds |
| ⌘ F | Search the library |
| S | Switch between Pixel and Frosted |
| L | Toggle lyrics |
| M | Cycle playback modes |
| 1–5 or ↑ / ↓ | Change the scene mood |
| Esc | Leave Now Playing |

Drag the waveform to seek. Click the banner or the arrow on the playback bar to expand Now Playing.

## Under the hood

- **Rendering** uses wgpu and WGSL shaders for the landscape, blur, and transitions. egui draws the controls and winit handles window events.
- **Playback** uses a local JavaScript for Automation bridge to the macOS Music app.
- **Lyrics** are off by default. When enabled, Tuns sends track metadata to [LRCLIB](https://lrclib.net/) to look up lyrics and caches results locally.

Run `cargo test --locked` for the test suite. The optional film tools use local production files that are excluded from this repository and are unnecessary for building the player.

Created by [Haoskyfog](https://github.com/Haoskyfog).
