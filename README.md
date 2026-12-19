# Waddle 2

Waddle 2 is a small plugin for sidechaining, made by Maxence Marchand, 2026.

![Version](https://img.shields.io/badge/version-0.1.0-f2d230?style=flat-square&labelColor=13171c)
![License](https://img.shields.io/badge/license-MIT-f2d230?style=flat-square&labelColor=13171c)
![Language](https://img.shields.io/badge/language-Rust-f2d230?style=flat-square&labelColor=13171c)
![Formats](https://img.shields.io/badge/formats-VST3%20%7C%20CLAP%20%7C%20AU-f2d230?style=flat-square&labelColor=13171c)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-f2d230?style=flat-square&labelColor=13171c)
![Downloads](https://img.shields.io/github/downloads/mxncmrchnd/waddle-2/total?style=flat-square&color=f2d230&labelColor=13171c)
![Repo Size](https://img.shields.io/github/repo-size/mxncmrchnd/waddle-2?style=flat-square&color=f2d230&labelColor=13171c)

![Waddle 2](docs/screenshot.png)

## Features

**Shape** : the type of envelope (exponential, linear, logarithmic or sine)

**Depth** : how much the volume ducks

**Curve** : how fast the volume gets back to its original level

**Rate** : 1/1, 1/2, 1/4 or 1/8, the frequency of the sidechain (default : 1/4)

**Duration** : how much of the cycle the volume takes to come back, set by dragging the handle on the envelope display. After that, the volume stays at its original level until the next cycle.

**Waveform** : the incoming audio is drawn behind the envelope as the host plays, fading out behind the playhead.

Short fixed fades join each cycle to the next, so the envelope never clicks.

## Requirements

- 64-bit Windows, macOS (Apple Silicon and Intel), or 64-bit Linux (glibc 2.35 or later, as in Ubuntu 22.04)
- A VST3 or CLAP host, or an AU host on macOS (Logic Pro, GarageBand)

## Installation

Download the zip for your plugin format from the [releases page](https://github.com/mxncmrchnd/waddle-2/releases),
unzip it, and move the plugin to the matching folder:

| Format | Windows | macOS | Linux |
| --- | --- | --- | --- |
| VST3 | `C:\Program Files\Common Files\VST3` | `~/Library/Audio/Plug-Ins/VST3` | `~/.vst3` |
| CLAP | `C:\Program Files\Common Files\CLAP` | `~/Library/Audio/Plug-Ins/CLAP` | `~/.clap` |
| AU | | `~/Library/Audio/Plug-Ins/Components` | |

The VST3 zip works on all three systems. CLAP has one zip per system.

Then rescan your plugins in your DAW.

### macOS: if the plugin is blocked

The plugin isn't notarized by Apple, so macOS may refuse to open it. To allow it, run the line
for your format in the Terminal, then rescan:

```bash
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/"Waddle 2.vst3"
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/"Waddle 2.clap"
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/Components/"Waddle 2.component"
```

## Build from source

Waddle 2 is built with [Truce](https://github.com/truce-audio/truce). You need:

- [Rust](https://rustup.rs) 1.95 or later
- Windows: [Visual Studio](https://visualstudio.microsoft.com/) or the [Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools), with "Desktop development with C++"
- macOS: the Xcode command line tools (`xcode-select --install`)
- Then the Truce command line tool: `cargo install cargo-truce`

```bash
git clone https://github.com/mxncmrchnd/waddle-2.git
cd waddle-2
cargo truce build          # bundles in target/bundles/
cargo truce install --vst3 # or --clap, --au; on Windows, from an Administrator prompt
```

Run the tests with `cargo test`.

## Built with Claude Code

Waddle 2 was developed with [Claude Code](https://claude.com/claude-code), Anthropic's
AI coding assistant, porting the original [Waddle](https://github.com/mxncmrchnd/waddle)
from JUCE to Truce.

## License

[MIT](LICENSE) © 2026 Maxence Marchand

The interface uses the Inter typeface by Rasmus Andersson
([`assets/fonts/OFL.txt`](assets/fonts/OFL.txt)) and, through Truce, Noto Music as a fallback for
music symbols. Both are licensed under the [SIL Open Font License 1.1](https://openfontlicense.org/).

<a href="https://truce.audio/"><img src="https://truce.audio/branding/built-with-truce-stacked.svg" alt="Built with Truce" height="86"></a>
