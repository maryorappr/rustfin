# Rustfin

**A native Rust desktop media player for Jellyfin.** The first target is Windows x64. Rustfin will connect directly to an existing Jellyfin server and use libmpv for video and audio playback.

**Project status** — Rustfin plays local video and audio files in a native window through libmpv, on Linux (X11 or XWayland). On Windows, only automated tests with short, silent, uncompressed test clips have been run, on one machine. Compressed formats, sound and manual playback have not been checked there. It loads device preferences at startup. Jellyfin connection and streaming are planned. No license has been selected.

## Develop in VS Code with Docker

1. Start Docker with Linux containers and install the VS Code **Dev Containers** extension.
2. Open the repository folder in VS Code. Press `Ctrl+Shift+P` and select **Dev Containers: Reopen in Container**.
3. Run `cargo run --locked -- "path/to/a video.mkv"` in the container terminal. This requires an X11 or XWayland display accessible from the container. The container includes libmpv and zenity, but is not configured to reach a host audio device, so expect silent playback there unless you forward PulseAudio or PipeWire. Without a display, run `cargo run --locked -- --version` to print the version and exit. After updating an existing container, run **Dev Containers: Rebuild Container** to install the new packages.

VS Code installs rust-analyzer inside the container, where it can use Rust and Cargo without a host Rust installation. Cargo keeps Linux build artifacts separate from the host's `target/` directory. Use the development checks below in the same terminal.

### Rebuilding the dev container

**Warning:** The first rebuild of a container without persistent storage discards its local data, including Codex history. Save anything you need first. Expect to download extensions and sign in to Codex once more.

For such a container, run **Dev Containers: Rebuild Container** once to enable persistent storage. If startup reports that an X11 library such as `libX11-xcb.so.1` is missing, rebuilding also installs the packages listed in `.devcontainer/Dockerfile`.

Subsequent rebuilds in the same workspace reuse Docker volumes for Codex settings, credentials and history, VS Code extensions, Cargo registry and Git dependencies, and Linux build artifacts. Only use Codex in a trusted workspace. Deleting these volumes removes their contents. Keep credentials out of the repository.

## Run locally

Install [stable Rust with Cargo](https://rustup.rs/) and the platform build tools recommended by the installer. Building needs no native media libraries. Running a player window needs libmpv, but no server.

On Windows, if the VS Code **Debug Rustfin** configuration does not find Cargo on
`PATH`, it falls back to `%USERPROFILE%\.cargo\bin`, the default rustup location.
After installing Rust, restart VS Code. CodeLLDB details are under
**Output > LLDB**.

### Install libmpv

Rustfin loads libmpv (client API 2, mpv 0.35 or later) when it starts. It does not bundle it.

- **Debian 12+ or Ubuntu 23.04+** — `sudo apt-get install libmpv2 zenity libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon-x11-0 libxrandr2`. Older releases that only ship `libmpv.so.1` are not supported.
- **Other Linux** — Install your distribution's mpv library package (such as `mpv-libs` or `mpv`) and zenity.
- **Windows** — Get a libmpv development build through [mpv.io](https://mpv.io/installation/) that matches your CPU architecture and put `libmpv-2.dll` next to `rustfin.exe` (for `cargo run`, in `target\debug\`). Rustfin does not search the current directory or `PATH` for it.
- **macOS** — Playback is not supported. The project builds, but `--version` and `--help` are the only useful commands.

### Play a file

```sh
cargo run --locked -- "/path/to/my video.mkv"
```

Quote paths that contain spaces. Put `--` before a file name that starts with a dash (`cargo run --locked -- -- -clip.mp4`). Without a file, Rustfin opens an idle window.

| Input | Action |
|---|---|
| `Space` | Play or pause; replay after the end |
| `Left` / `Right` | Seek 10 seconds (hold to repeat) |
| `Up` / `Down` | Raise or lower volume by 5 points, from 0 to 100 (hold to repeat) |
| `M` | Toggle mute |
| `[` / `]` | Decrease or increase speed to the next multiple of 0.1x, from 0.25x to 4x |
| `Backspace` | Reset speed to 1x |
| `F` or `F11` | Enter or leave fullscreen (entering needs an open file) |
| `O` | Choose a file |
| Drop a file on the window | Play it (depends on the desktop) |
| `Esc` | Leave fullscreen, or quit when windowed |
| `Q` or close the window | Quit |

Errors appear in the terminal, the title bar and over the video. Playback controls have no effect until a file is open. The Linux file chooser uses the desktop's XDG portal and falls back to zenity. If zenity is needed but missing, Rustfin reports it; pass the path on the command line instead.

File chooser and drop limitations:

- A zenity that starts but cannot show a window (for example without a display) looks like a cancelled dialog. Check the terminal output.
- zenity cannot return a path that is not valid UTF-8. Rustfin reports an error; pass such a path on the command line.
- The portal dialog is attached to the Rustfin window. The zenity dialog is not and may open behind it.
- On Windows, mpv's child window covers Rustfin's drop target. With mpv 0.36 or later, mpv's own drop handling is turned off, so dropping a file on the video area is expected to do nothing; use `O` instead. With mpv 0.35, mpv may load the dropped item itself, skipping Rustfin's file checks and leaving the old name in the title. Both cases are untested.

### Playback limitations

- Format and codec support is whatever your installed libmpv and FFmpeg provide. Not every file will play, and DRM-protected media will not.
- Hardware decoding is used when mpv considers it safe, otherwise software decoding. Messages about missing CUDA, VA-API or VDPAU drivers are usually harmless.
- There is no on-screen control bar, track or subtitle selection, or resume yet. mpv's default track selection and subtitle loading apply.
- HDR output and color management are untested.
- Only open files you trust. Media parsers run inside the Rustfin process, and playlist files can refer to other files or network streams.

### Preferences

Rustfin reads optional device preferences at startup, including for `--version` and `--help`. It does not write this file yet. `theme` is requested for the native window and its title bar; a Linux window manager may ignore it. `reduced_motion` has no effect yet.

| Platform | File |
|---|---|
| Windows | `%APPDATA%\rustfin\preferences.json` |
| macOS | `~/Library/Application Support/rustfin/preferences.json` |
| Linux | `$XDG_CONFIG_HOME/rustfin/preferences.json`, or `~/.config/rustfin/preferences.json` |

```json
{ "version": 1, "theme": "dark", "reduced_motion": true }
```

`theme` is `system`, `light` or `dark`. Omitted settings use their defaults. If the file is malformed, unreadable or from an unsupported version, Rustfin starts with defaults, prints a warning without the file's contents and leaves the file unchanged.

## Development checks

Run the same formatting, lint and test checks as CI from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The libmpv integration tests are skipped by default. They need libmpv but no audio device. `repeated_open_close` also needs a display, because it opens and closes 20 real windows. So does the Windows-only `libmpv_surface_recovers_from_a_missed_resize`, which opens one. Leave those windows alone while the tests run.

On Linux:

```sh
cargo test --workspace --locked -- --ignored
```

Without a display, add `--skip repeated_open_close`.

On Windows, that command cannot find `libmpv-2.dll`, because Cargo puts the test programs in other folders. With the DLL in `target\debug\`, run this in PowerShell to copy each test program next to it and run the skipped tests:

```powershell
cargo test --workspace --locked --no-run --message-format=json | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.executable -and $_.profile.test } | ForEach-Object { $exe = Copy-Item $_.executable target\debug -PassThru; & $exe.FullName --ignored; "$($exe.Name) exit=$LASTEXITCODE" }
```

Every line that ends in `exit=` should show `0`.

### Optional Docker checks

With Docker running Linux containers, run these commands from the repository root. No host Rust installation is required.

```sh
docker build -t rustfin-dev .
docker run --rm rustfin-dev
```

The build checks formatting, runs Clippy and tests, and compiles the Linux release binary. Rebuild after editing the source. The container prints the version and exits. Desktop windows and media playback need separate native testing.

## Release builds

Pushing a version tag such as `v0.1.0` runs the [release workflow](.github/workflows/ci.yml). Once all six builds pass, it creates a **draft GitHub release** with Windows ZIP archives and macOS and Linux tarballs for x64 and ARM64. Review the draft before publishing. Windows x64 remains the first target for desktop playback.

## First playable milestone

Sign in to a standard Jellyfin server, browse an authorized library, play an episode, stop it and resume from the saved position. This must work with an ordinary user account and no extra server software.

## Desktop roadmap

| Phase | Estimated developer days | Exit test |
|---|---:|---|
| [0 · Native player foundation](docs/player-plan.md#phase-0) | 3–5 | A packaged development build opens a window, plays a local test clip and closes cleanly. |
| [1 · First Jellyfin stream](docs/player-plan.md#phase-1) | 5–8 | Sign in, select a video, play it, stop it and resume at the saved position on a stock server. |
| [2 · Home and library experience](docs/player-plan.md#phase-2) | 6–10 | A user can navigate a large movie and TV library without leaving the native interface. |
| [3 · Playback controls and queues](docs/player-plan.md#phase-3) | 5–8 | Watch consecutive episodes with keyboard, mouse or controller and return to the prior page in a window. |
| [4 · Audio, video and streaming compatibility](docs/player-plan.md#phase-4) | 7–12 | Play common direct-play and transcoded media with correct audio, subtitles and color. |
| [5 · Smart playback and preferences](docs/player-plan.md#phase-5) | 3–6 | Skip configured segments on the correct boundaries and control the player from native settings. |
| [6 · Additional Jellyfin media](docs/player-plan.md#phase-6) | 6–12 | Browse and play music, personal videos and live television where the server offers them. |
| [7 · Release and performance](docs/player-plan.md#phase-7) | 5–9 | Install and update a Windows x64 player independently of any optional backend. |

These are initial estimates for one experienced developer. Allow **8–13 days** for first playback with resume and **40–70 days** for the desktop pilot, before contingency, hardware availability and release review. Revisit estimates after the rendering prototype.

## Start here

1. [Player plan](docs/player-plan.md) — 18 implementation tasks, file boundaries and test cases.
2. [Architecture](docs/design.md) — playback, account isolation and server integration.
3. [Validation](docs/validation.md) — compatibility, performance, privacy and release criteria.
4. [Optional private requests](docs/optional-requests.md) — a separate server feature for households that want request-based libraries.

## First sprint

- **Day 1** — Launch a windowed Home screen using the startup state.
- **Days 2–3** — Embed libmpv, draw a playback overlay and test resizing, keyboard focus and teardown using synthetic media.
- **Days 4–5** — Verify hardware and software decoding, select the UI toolkit and start the Jellyfin login flow if the rendering checks pass.

## Optional server integration

The player will work without a request server. An optional companion can let users request titles, reuse existing files and manage private libraries. It has its own deployment, tests and release schedule. Normal browsing and playback never depend on it.

Rustfin is an independent project. [Jellyfin](https://jellyfin.org/) and [mpv](https://mpv.io/) are separate upstream projects.
