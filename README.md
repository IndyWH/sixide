# Sixide

A six-voice analogue-style synthesizer in Rust, with an arp and a chord sequencer built in. It is a rewrite of
[Ultramaster KR-106](https://github.com/kayrockscreenprinting/ultramaster_kr106), which models the Roland
Juno-60 of 1982 and Juno-106 of 1984. It is a sister to [Dexide](https://github.com/IndyWH/dexide).

![The Sixide window](docs/sixide.png)

- **The same sound.** 259,453,616 samples were compared with KR-106. Every one matched.
- **Two synths in one.** One button changes between the 60 and the 106.
- **A panel you can read.** You see the wave, the filter and the envelope as you move them.
- **Up to 16 notes at once.** It starts with 6, like the hardware.
- **An arp built in.** Hold a chord and Sixide plays it for you, in time with your song.
- **A chord sequencer built in.** Pick chords, line them up, and Sixide plays them. It can feed the arp.
- **256 sounds included**, and room for your own.
- **Free and open**, for Linux, Windows and Mac.

It runs in three ways:

- on its own, as a desktop app on Linux, Windows and macOS
- as a CLAP or VST3 plugin in a music program
- as an Audio Unit in Logic on a Mac

## What has been tested

| | |
|---|---|
| Linux desktop app | Works on Ubuntu with a real sound card |
| CLAP and VST3 on Linux | Pass clap-validator and pluginval at its highest level (10), and the VST3 plays in Carla. Not tried in a full music program yet |
| Mac app and Audio Unit | Not tried by a person yet. GitHub builds them and runs Apple's own test (auval) before each release |
| A real MIDI keyboard | Not tried yet |
| Windows app and plugins | GitHub builds them on Windows and runs pluginval on the VST3, without the window tests, before each release. The app and the plugin window were checked in Wine, a Windows emulator. Nobody has played it on a Windows PC yet |

If you try one of these, please open an issue and say how it went.

## Install on Linux

1. Download `sixide-linux-x86_64.zip` from the [Releases page](https://github.com/IndyWH/sixide/releases) and unzip it.
2. Open a terminal in the `sixide` folder.
3. Run `./scripts/install-linux.sh`

It needs Ubuntu 24.04 or newer, or another system with glibc 2.39.

To compile it yourself, install [Rust](https://rustup.rs) and run
`sudo apt install build-essential pkg-config libasound2-dev`. Then clone this repository and run the
same script.

Everything goes into your home folder: `~/.local/bin/sixide`, `~/.clap/Sixide.clap` and
`~/.vst3/Sixide.vst3`.

## Install on Windows

1. Download `sixide-windows-x86_64.zip` from the [Releases page](https://github.com/IndyWH/sixide/releases).
2. Right-click it and choose Extract All.
3. Open the `Sixide` folder and double-click `Sixide.exe`.

Windows may say it protected your PC, because the program is not signed. Choose More info, then
Run anyway.

To use Sixide in a music program, copy `Sixide.vst3` into `C:\Program Files\Common Files\VST3`, or
`Sixide.clap` into `C:\Program Files\Common Files\CLAP`. Make the folder if it is not there.

To compile it yourself, install [Rust](https://rustup.rs) with the Visual Studio C++ build tools and run
`cargo build --release -p sixide-app -p sixide-plugin`.

## Install on a Mac

1. Download `sixide-mac.zip` from the [Releases page](https://github.com/IndyWH/sixide/releases) and
   unzip it in your Downloads folder.
2. Open Terminal and run `bash ~/Downloads/Sixide/install.sh`
3. Start Logic. Sixide is under AU Instruments, in the group Sixide.

It is made for Apple and Intel Macs with macOS 11 or newer. Sixide is not signed with a paid Apple account,
so macOS would block it. The script lifts that block for Sixide only, and copies the app and the plugins
into your own folders.

To compile it yourself, run `xcode-select --install`, install [Rust](https://rustup.rs), clone this
repository and run `./scripts/install-mac.sh`

## Playing

These keys work in the desktop app:

| Keys | What they do |
|---|---|
| `A S D F G H J K L ;` | white keys |
| `W E T Y U O P` | black keys |
| `Z`, `X` | an octave down, up |
| `C`, `V` | hit softer, harder |
| `1`, `2` | bend the pitch down, up |
| `3` | push the bender, which brings in the LFO |
| space | play or stop the line of chords |
| left, right | the sound before, the next one |
| Escape | silence |

In the app and the plugin:

- Drag a control, or turn the mouse wheel over it. With Shift it moves slowly.
- A double click brings back the value that was saved with the sound.
- Right-click a control to type a number, or to tie it to a knob of your MIDI keyboard.

Some sounds go above full level when you play chords, as they do in KR-106. The desktop app has a limiter for
this. The plugin leaves the sound alone, so turn down Volume or the track if the meter goes red.

Your own sounds are in `~/.local/share/Sixide/sounds.json` on Linux, `%APPDATA%\Sixide\sounds.json` on Windows and
`~/Library/Application Support/Sixide/sounds.json` on a Mac. A sound you save takes the place of a built-in
one, which you can bring back at any time.

## The arp

![The Arp tab](docs/arp.png)

The red light on the tab switches it on. Hold a chord and it plays the notes one after the other. **Pulse**
holds the beat and **Run** fills the gaps, in one of 48 shapes. In a music program it follows the song's
tempo and bars.

## The chords

![The Chords tab](docs/chords.png)

The Chords tab holds 16 chords and a line to put them on, with 26 sets to start from. The brighter a chord,
the more naturally it follows the chosen one. In a music program the line follows the song, and the keys are
free for a tune on top.

Both tabs come from Dexide. [Its page](https://github.com/IndyWH/dexide#the-arp) explains them in full.

## How close it is to KR-106

The same notes and settings were played through both programs and every sample was compared.

- The 256 built-in sounds: 83,001,344 samples, all identical
- 1,000 random runs, with the settings moving while notes play: 176,452,272 samples, all identical. For these,
  one fault in KR-106 was mended first. It is the first point below

This was measured on Linux. The maths functions of Windows and macOS round the last bit of some answers in
another way. You cannot hear it in most sounds. In a few, where the filter howls by itself, the howl can meet the
notes a little differently.

`tests/reference/` holds the programs that do this. They were compared with KR-106 2.5.13, commit bc15cae.

These things differ on purpose:

1. In KR-106, the chorus goes silent if its button moves from I to II and back within 5 milliseconds. Here it
   comes back.
2. MIDI takes effect at its own sample. KR-106 moves it to the start of the buffer.
3. Up to 16 notes at once. KR-106 stops at 10.
4. Below a sample rate of about 8 kHz, which music programs do not use, KR-106's noise grows without end. Here
   it does not.
5. KR-106's own arp, its Juno-6 model and the LFO that follows the song are not here.

Projects saved by KR-106 inside a music program do not open in Sixide.

## Speed

Six notes held on the sound Choir took 3.7% of one processor core in Sixide and 11.5% in KR-106. This is the
sound engine alone, without a window, on a cloud computer on 26 December 2026.

## The code

| Folder | What it does |
|---|---|
| `crates/engine` | The sound: oscillators, filter, envelope, LFO, chorus, voices, the arp and the chords. No dependencies |
| `crates/core` | The parameters, sounds, saved state, and the link between window and sound |
| `crates/ui` | The window, used by both the app and the plugin |
| `crates/app` | The desktop app: sound card and MIDI |
| `crates/plugin` | The CLAP, VST3 and Audio Unit plugin |

`cargo test --workspace` runs the tests.

## How it was made

Sixide was directed by Herath M W I Herath. The code was written by Claude, the AI made by Anthropic, and
checked sample by sample against KR-106.

## Licence and credits

Sixide is under the GNU GPL, version 3 only ([LICENSE](LICENSE)), as is KR-106.

- **Ultramaster KR-106**: Karl LaRocca and David Mansfield, GPL v3. Its circuits, measurements and curves are
  the heart of this program. Changed here: translated to Rust, with the differences above
- **The Juno-106's own program**: taken apart by Gordon Pearce. KR-106's envelope, LFO and filter follow it
- **Half-band filters**: Laurent de Soras' HIIR library
- **Sounds**: the 256 built-in sounds are the factory sounds of the Juno-60 and Juno-106. They were made by
  Roland and come here by way of KR-106. Roland has not approved this program
- **Arp and chords**: from Dexide
- **Fonts**: Atkinson Hyperlegible Next, Braille Institute, and VT323, Peter Hull. Both are under the SIL Open
  Font License, which is in `assets/fonts`

Roland and Juno are names of Roland Corporation, which has no connection with this project.
