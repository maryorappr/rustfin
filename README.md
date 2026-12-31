# Rustfin

**A native Rust desktop media player for Jellyfin.** The first target is Windows x64. Rustfin will connect directly to an existing Jellyfin server and use libmpv for video and audio playback.

**Project status** — The starter binary prints its name and version, then opens an empty native window that stays open until closed. Jellyfin connection and playback are planned. No license has been selected.

## Develop in VS Code with Docker

1. Start Docker with Linux containers and install the VS Code **Dev Containers** extension.
2. Open the repository folder in VS Code. Press `Ctrl+Shift+P` and select **Dev Containers: Reopen in Container**.
3. Run `cargo run --locked` in the container terminal. The starter prints `Rustfin 0.1.0` and opens a window, which requires an X11 or XWayland display accessible from the container. Without a display, run `cargo run --locked -- --version` to print the version and exit.

VS Code installs rust-analyzer inside the container, where it can use Rust and Cargo without a host Rust installation. Cargo keeps Linux build artifacts separate from the host's `target/` directory. Use the development checks below in the same terminal.

### Rebuilding the dev container

If you use Magpie, set the host environment variable `RUSTFIN_DOCKER_NETWORK` to the existing Docker network where Magpie has the alias `magpie`. For example, on Windows run `[Environment]::SetEnvironmentVariable('RUSTFIN_DOCKER_NETWORK', 'rustfin-personal', 'User')` in PowerShell. Fully quit and reopen VS Code once so it sees the setting. Each rebuild will join that network automatically.

Leave the variable unset to use Docker's default bridge. If the configured network is missing, Docker cannot create the container. Start the service that provides the network or unset the variable and restart VS Code.

**Warning:** The first rebuild of a container without persistent storage discards its local data, including Codex history. Save anything you need first. Expect to download extensions and sign in to Codex once more.

For such a container, run **Dev Containers: Rebuild Container** once to enable persistent storage. If startup reports that an X11 library such as `libX11-xcb.so.1` is missing, rebuilding also installs the packages listed in `.devcontainer/Dockerfile`.

Subsequent rebuilds in the same workspace reuse Docker volumes for Codex settings, credentials and history, VS Code extensions, Cargo registry and Git dependencies, and Linux build artifacts. Only use Codex in a trusted workspace. Deleting these volumes removes their contents. Keep credentials out of the repository.

## Run locally

Install [stable Rust with Cargo](https://rustup.rs/) and the platform build tools recommended by the installer. From the repository root, run `cargo run --locked`. The current build prints `Rustfin 0.1.0` and opens a native window, so it requires a graphical display. It needs no server or libmpv; Cargo downloads the Rust dependencies, including `winit`.

On Linux, the window requires an X11 or XWayland display and the X11 runtime libraries. On Debian or Ubuntu, install `libx11-6`, `libx11-xcb1`, `libxcursor1`, `libxi6`, `libxkbcommon-x11-0` and `libxrandr2`.

## Development checks

Run the same formatting, lint and test checks as CI from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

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

- **Day 1** — Add startup preferences and launch a windowed Home screen.
- **Days 2–3** — Embed libmpv, draw a playback overlay and test resizing, keyboard focus and teardown using synthetic media.
- **Days 4–5** — Verify hardware and software decoding, select the UI toolkit and start the Jellyfin login flow if the rendering checks pass.

## Optional server integration

The player will work without a request server. An optional companion can let users request titles, reuse existing files and manage private libraries. It has its own deployment, tests and release schedule. Normal browsing and playback never depend on it.

Rustfin is an independent project. [Jellyfin](https://jellyfin.org/) and [mpv](https://mpv.io/) are separate upstream projects.
