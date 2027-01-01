# Rustfin desktop player implementation plan

**Goal** — Deliver the complete native playback experience on Windows x64 with standard Jellyfin accounts.

**Architecture** — An event-driven desktop UI consumes a Jellyfin API adapter and controls libmpv. Keep session state independent from the video surface so the application can recover from network and renderer failures.

**Tech stack** — Rust stable, Cargo, Tokio, reqwest, serde, SQLite for disposable caches, an OS credential vault, libmpv and Slint for the UI ([toolkit decision](design.md#toolkit-decision)).

**Spec** — [Architecture](design.md) · [Release tests](validation.md) · [Roadmap](../README.md)

## Global constraints

The base build must pass offline tests without a server or companion service. Use a disposable stock server for integration checks. All task paths are relative to `crates/rustfin/` unless explicitly marked as workspace paths. Signatures describe module boundaries, with shared ID and time types defined in the owning module.

## Current status

The [binary](../crates/rustfin/src/main.rs) plays local files in a native winit window through libmpv on Linux (X11 or XWayland), with keyboard controls, a file chooser and drag and drop. On Windows, only automated tests with short, silent, uncompressed test clips have been run, on one machine. Compressed formats, sound and manual playback have not been checked there. The player adapter is in `src/player/mpv.rs`, with tests in the same file and in `tests/surface.rs`. Tests that need libmpv are skipped by default. At startup the binary loads versioned preferences and requests the saved theme for the window. Slint is the [chosen UI toolkit](design.md#toolkit-decision), but the binary does not use it yet. The Slint UI, a Home screen, preference editing, packaging and all Jellyfin features are still to do, so the unchecked items below remain open, including where part of the behavior exists.

## Review focus

| Risk | Test |
|---|---|
| An old response shows another account's library | switch_clears_artwork and cancellation_drops_old_results |
| A late callback corrupts the next item's progress | old_session_ignored |
| Hardware video fails after a display change | monitor_removed and decode_failure_falls_back |
| Auto-skip loops or cuts a post-credit scene | backward_seek_plays and post_credit_scene_playable |
| The player accidentally requires a private server add-on | stock_server_only |

## Test and commit workflow

For each task, first add the named test file and verify the expected failure. Implement the smallest useful behavior, then run the suite and any manual checks. For each phase run `cargo fmt --all -- --check`, `cargo clippy -p rustfin --all-targets -- -D warnings` and `cargo test -p rustfin`. Review the diff for private information before committing. Record unsupported hardware explicitly in the release matrix.

## File map

- **Workspace and CI** — `src/lib.rs`, `src/main.rs`, `src/config.rs` and `tests/startup.rs`.
- **Video surface and rendering** — `src/player/mpv.rs`, `src/ui/surface.rs` and `tests/surface.rs`.
- **Connect and sign in** — `src/server/client.rs`, `src/server/session.rs`, `src/ui/connect.rs` and `tests/login.rs`.
- **Browse and play a first title** — `src/server/library.rs`, `src/ui/library.rs`, `src/server/playback.rs` and `tests/stream.rs`.
- **Report playback state** — `src/player/progress.rs`, `src/server/sessions.rs` and `tests/resume.rs`.
- **Home, navigation and profiles** — `src/ui/home.rs`, `src/ui/navigation.rs`, `src/cache.rs` and `tests/home.rs`.
- **Search and title details** — `src/ui/search.rs`, `src/ui/details.rs`, `src/ui/series.rs` and `tests/browse.rs`.
- **Window and input state** — `src/window.rs`, `src/ui/controls.rs`, `src/input.rs` and `tests/window.rs`.
- **Queue and autoplay** — `src/player/queue.rs`, `src/ui/up_next.rs` and `tests/queue.rs`.
- **Source negotiation and recovery** — `src/player/source.rs`, `src/server/transcode.rs`, `src/player/buffer.rs` and `tests/sources.rs`.
- **Decoder and display pipeline** — `src/player/video.rs`, `src/ui/statistics.rs` and `tests/video.rs`.
- **Audio and subtitles** — `src/player/audio.rs`, `src/player/subtitles.rs`, `src/ui/tracks.rs` and `tests/tracks.rs`.
- **Segment engine** — `src/player/segments.rs`, `src/ui/skip.rs` and `tests/segments.rs`.
- **Preferences and diagnostics** — `src/ui/settings.rs`, `src/diagnostics.rs` and `tests/settings.rs`.
- **Music and personal media** — `src/ui/music.rs`, `src/ui/personal.rs`, `src/player/music.rs` and `tests/music.rs`.
- **Live TV and remote control** — `src/ui/live.rs`, `src/server/live.rs`, `src/server/events.rs` and `tests/live.rs`.
- **Performance and reliability** — `src/metrics.rs`, `benches/library.rs`, `docs/benchmarks.md` and `tests/performance.rs`.
- **Distribution and release gates** — `packaging/windows/`, `docs/release.md`, `docs/support.md` and `tests/release.rs`.

<a id="phase-0"></a>

## Phase 0 · Native player foundation

**Estimate** — 3–5 developer days. **Exit test** — A packaged development build opens a window, plays a local test clip and closes cleanly.

### 1. Workspace and CI

**Interface** — `load_preferences(bytes: &[u8]) -> Result<Preferences>`

- [x] Create a Cargo workspace and rustfin crate, lock dependencies and set up CI for formatting, linting and tests.
- [x] Add `tests/startup.rs`. fresh_profile opens Home windowed. corrupt_preferences recovers. No optional service is configured.
- [x] Run `cargo test -p rustfin --test startup` and confirm the test fails for the missing behavior.
- [x] Implement in `src/lib.rs`, `src/main.rs`, `src/config.rs`. Load versioned preferences with safe defaults and recover malformed settings without exposing account data.
- [x] Rerun `cargo test -p rustfin --test startup`. Confirm the suite and applicable manual checks pass.
- [x] Commit the reviewed files and required exports with the message `feat: add startup preferences`.

### 2. Video surface and rendering

**Interface** — `open(source: PlaybackSource) -> Result<PlayerHandle>`

- [ ] Add `tests/surface.rs`. drop_releases_player and repeated_open_close pass. Verify a 30-minute sample, resizing, fullscreen transitions, GPU decode and software fallback. Record the toolkit decision.
- [ ] Run `cargo test -p rustfin --test surface -- --ignored` and confirm the test fails for the missing behavior. Without `--ignored`, no surface test runs. On Windows, use the PowerShell command in the [README](../README.md#development-checks) instead, so the tests can find `libmpv-2.dll`.
- [ ] Implement in `src/player/mpv.rs`, `src/ui/surface.rs`. Prototype GPUI and Slint with the same libmpv surface. Choose one based on GPU presentation, overlays, DPI, keyboard focus, accessibility and packaging. Keep callbacks off the UI thread and synchronize teardown.
- [ ] Rerun `cargo test -p rustfin --test surface -- --ignored`, or the README's PowerShell command on Windows. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement video surface and rendering`.

<a id="phase-1"></a>

## Phase 1 · First Jellyfin stream

**Estimate** — 5–8 developer days. **Exit test** — Sign in, select a video, play it, stop it and resume at the saved position on a stock server.

### 3. Connect and sign in

**Interface** — `connect(server: ServerUrl, auth: Login) -> Result<Session>`

- [ ] Add `tests/login.rs`. base_path_preserved, expired_session_prompts and secrets_absent_from_logs pass. Log out and verify the saved session is removed.
- [ ] Run `cargo test -p rustfin --test login` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/server/client.rs`, `src/server/session.rs`, `src/ui/connect.rs`. Support server URLs with reverse-proxy base paths, public server information, username/password login and Quick Connect when available. Persist tokens through the OS credential vault. Handle invalid certificates and expired sessions.
- [ ] Rerun `cargo test -p rustfin --test login`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement connect and sign in`.

### 4. Browse and play a first title

**Interface** — `play_item(session: &Session, item: ItemId) -> Result<PlaybackSource>`

- [ ] Add `tests/stream.rs`. regular_member_can_play, inaccessible_item_denied and no_request_service pass. Show a real video from a disposable Jellyfin instance.
- [ ] Run `cargo test -p rustfin --test stream` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/server/library.rs`, `src/ui/library.rs`, `src/server/playback.rs`. List permitted libraries and a paged video list. Request playback information using actual client capabilities. Select a compatible direct stream, pass scoped authorization to mpv and never forward session headers to unrelated hosts.
- [ ] Rerun `cargo test -p rustfin --test stream`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement browse and play a first title`.

### 5. Report playback state

**Interface** — `report(event: PlaybackEvent) -> Result<()>`

- [ ] Add `tests/resume.rs`. tick_round_trip, duplicate_stop and old_session_ignored pass. Stop a video mid-play, reopen it and confirm the resume point in a second Jellyfin client.
- [ ] Run `cargo test -p rustfin --test resume` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/player/progress.rs`, `src/server/sessions.rs`. Report start, time, pause, seek and stop against the correct play session. Convert server ticks at one boundary. Flush final state once and reject stale callbacks after a source change.
- [ ] Rerun `cargo test -p rustfin --test resume`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement report playback state`.

<a id="phase-2"></a>

## Phase 2 · Home and library experience

**Estimate** — 6–10 developer days. **Exit test** — A user can navigate a large movie and TV library without leaving the native interface.

### 6. Home, navigation and profiles

**Interface** — `home(session: &Session) -> Result<HomeModel>`

- [ ] Add `tests/home.rs`. switch_clears_artwork, cancellation_drops_old_results and back_restores_focus pass. Check empty, slow, offline and large libraries.
- [ ] Run `cargo test -p rustfin --test home` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/ui/home.rs`, `src/ui/navigation.rs`, `src/cache.rs`. Build Continue Watching, Next Up, recently added, favorites, libraries, account selection and server switching. Restore scroll position and focus on Back. Virtualize rows and limit disk and memory caches by server and account.
- [ ] Rerun `cargo test -p rustfin --test home`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement home, navigation and profiles`.

### 7. Search and title details

**Interface** — `browse(query: LibraryQuery) -> Result<Page<Item>>`

- [ ] Add `tests/browse.rs`. stale_search_discarded, episode_order, missing_artwork and versions_select_correct_source pass. Verify remote changes appear after refresh.
- [ ] Run `cargo test -p rustfin --test browse` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/ui/search.rs`, `src/ui/details.rs`, `src/ui/series.rs`. Add debounced search, filters, sorting, genres, collections, cast, related titles, trailers, watched state and favorites. Include season and episode lists, specials, versions, Play and Resume. Fetch only permitted items.
- [ ] Rerun `cargo test -p rustfin --test browse`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement search and title details`.

<a id="phase-3"></a>

## Phase 3 · Playback controls and queues

**Estimate** — 5–8 developer days. **Exit test** — Watch consecutive episodes with keyboard, mouse or controller and return to the prior page in a window.

### 8. Window and input state

**Interface** — `transition(state: WindowState, event: InputEvent) -> WindowState`

- [ ] Add `tests/window.rs`. home_rejects_fullscreen, quit_fullscreen_reopens_windowed, back_restores_bounds and monitor_removed pass. Verify Escape, end-of-file and error exits.
- [ ] Run `cargo test -p rustfin --test window` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/window.rs`, `src/ui/controls.rs`, `src/input.rs`. Provide play, pause, seek, scrubbing, chapter navigation, speed, volume, mute, elapsed and remaining time, auto-hiding controls, remappable shortcuts and media keys. Support keyboard focus, gamepad navigation and high DPI. Only a deliberate action inside video enters fullscreen.
- [ ] Rerun `cargo test -p rustfin --test window`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement window and input state`.

### 9. Queue and autoplay

**Interface** — `advance(queue: &Queue, event: EndReason) -> NextAction`

- [ ] Add `tests/queue.rs`. manual_stop_no_autoplay, finale_stops, blocked_next_item and cancel_countdown pass. Confirm no duplicate progress sessions.
- [ ] Run `cargo test -p rustfin --test queue` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/player/queue.rs`, `src/ui/up_next.rs`. Add play next, reorder, remove, shuffle, repeat, next episode countdown, cancel and configurable autoplay. Preserve playback across seamless episode transitions. Recheck permission before opening each item.
- [ ] Rerun `cargo test -p rustfin --test queue`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement queue and autoplay`.

<a id="phase-4"></a>

## Phase 4 · Audio, video and streaming compatibility

**Estimate** — 7–12 developer days. **Exit test** — Play common direct-play and transcoded media with correct audio, subtitles and color.

### 10. Source negotiation and recovery

**Interface** — `select_source(info: PlaybackInfo, caps: Capabilities) -> Result<StreamPlan>`

- [ ] Add `tests/sources.rs`. direct_preferred, remux_before_transcode, hls_seek_resume and cancelled_transcode_released pass. Test with bandwidth limits and server restart.
- [ ] Run `cargo test -p rustfin --test sources` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/player/source.rs`, `src/server/transcode.rs`, `src/player/buffer.rs`. Handle direct play, remux and server transcode including HLS, bitrate limits, track changes, interrupted connections, bounded reconnect, seek recovery and stopping abandoned transcodes. Show the reason for a fallback.
- [ ] Rerun `cargo test -p rustfin --test sources`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement source negotiation and recovery`.

### 11. Decoder and display pipeline

**Interface** — `configure_video(caps: DisplayCaps, prefs: VideoPrefs) -> VideoPlan`

- [ ] Add `tests/video.rs`. unsupported_hdr_tonemaps, decode_failure_falls_back and display_mode_restored pass. Qualify H.264, HEVC, VP9 and AV1 with 1080p and 4K samples. Document device-dependent limitations.
- [ ] Run `cargo test -p rustfin --test video` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/player/video.rs`, `src/ui/statistics.rs`. Implement hardware decode selection and software fallback, SDR and HDR output, tone mapping, scaling, aspect ratio, deinterlacing and optional refresh-rate matching. Expose codec, dropped frames, bitrate, buffer usage and decoder in playback statistics.
- [ ] Rerun `cargo test -p rustfin --test video`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement decoder and display pipeline`.

### 12. Audio and subtitles

**Interface** — `choose_tracks(tracks: &[Track], prefs: TrackPrefs) -> Selection`

- [ ] Add `tests/tracks.rs`. forced_subtitle_priority, audio_device_removed, subtitle_offset and unsupported_track_fallback pass. Confirm sync after seek and output changes.
- [ ] Run `cargo test -p rustfin --test tracks` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/player/audio.rs`, `src/player/subtitles.rs`, `src/ui/tracks.rs`. Offer device selection, stereo and multichannel output, passthrough where supported, audio delay, language priority and commentary selection. Support embedded and external SRT, ASS and PGS, forced and hearing-impaired tracks, offset, styling and burn-in fallback.
- [ ] Rerun `cargo test -p rustfin --test tracks`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement audio and subtitles`.

<a id="phase-5"></a>

## Phase 5 · Smart playback and preferences

**Estimate** — 3–6 developer days. **Exit test** — Skip configured segments on the correct boundaries and control the player from native settings.

### 13. Segment engine

**Interface** — `skip_target(position: Ticks, markers: &[Segment], prefs: &Preferences) -> SkipAction`

- [ ] Add `tests/segments.rs`. synthetic_intro_10_to_25 jumps once. backward_seek_plays, no_recap_no_jump, overlap_is_bounded and post_credit_scene_playable pass.
- [ ] Run `cargo test -p rustfin --test segments` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/player/segments.rs`, `src/ui/skip.rs`. Consume Jellyfin media segments for intro, recap, outro, preview and commercial. Offer Ask, Automatic and Off per type. Suppress loops on backward seeks, handle overlap and invalid markers, and preserve post-credit scenes. Explain missing markers without guessing timestamps.
- [ ] Rerun `cargo test -p rustfin --test segments`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement segment engine`.

### 14. Preferences and diagnostics

**Interface** — `apply_preferences(change: PreferenceChange) -> Result<Preferences>`

- [ ] Add `tests/settings.rs`. persist_per_account, reset_one_section and report_hides_private_data pass. Verify settings are keyboard accessible.
- [ ] Run `cargo test -p rustfin --test settings` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/ui/settings.rs`, `src/diagnostics.rs`. Add theme, text scale, reduced motion, language, shortcut, quality, cache, track, autoplay and skip settings. Include reset by section and a previewable redacted support report. Link to server administration in the default browser for users with permission.
- [ ] Rerun `cargo test -p rustfin --test settings`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement preferences and diagnostics`.

<a id="phase-6"></a>

## Phase 6 · Additional Jellyfin media

**Estimate** — 6–12 developer days. **Exit test** — Browse and play music, personal videos and live television where the server offers them.

### 15. Music and personal media

**Interface** — `build_queue(selection: MediaSelection) -> Result<Queue>`

- [ ] Add `tests/music.rs`. album_order, background_audio, chapter_resume and no_audio_after_logout pass. Verify media keys and queue continuity.
- [ ] Run `cargo test -p rustfin --test music` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/ui/music.rs`, `src/ui/personal.rs`, `src/player/music.rs`. Add artists, albums, playlists, tracks, gapless playback where supported, shuffle, repeat, background audio, a mini-player and playback of personal videos. Support long-form audio resume and chapters.
- [ ] Rerun `cargo test -p rustfin --test music`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement music and personal media`.

### 16. Live TV and remote control

**Interface** — `handle_event(session: &Session, event: ServerEvent) -> Result<()>`

- [ ] Add `tests/live.rs`. no_tuner_hides_guide, live_session_closed, unauthorized_command_ignored and reconnect_no_duplicate_listeners pass. Use a test tuner or recorded protocol fixtures and flag unverified hardware.
- [ ] Run `cargo test -p rustfin --test live` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/ui/live.rs`, `src/server/live.rs`, `src/server/events.rs`. Capability-gate channel guide, live playback, recordings and permitted recording controls. Handle Jellyfin session commands, library updates and reconnects. Clean up live sessions on stop.
- [ ] Rerun `cargo test -p rustfin --test live`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement live tv and remote control`.

<a id="phase-7"></a>

## Phase 7 · Release and performance

**Estimate** — 5–9 developer days. **Exit test** — Install and update a Windows x64 player independently of any optional backend.

### 17. Performance and reliability

**Interface** — `summarize(samples: &[Run]) -> BenchmarkReport`

- [ ] Add `tests/performance.rs`. bounded_cache and repeated_playback_no_growth pass. Complete five comparable runs and a two-hour playback soak. Publish only anonymized aggregates and reproducible sample characteristics.
- [ ] Run `cargo test -p rustfin --test performance` and confirm the test fails for the missing behavior.
- [ ] Implement in `src/metrics.rs`, `benches/library.rs`, `docs/benchmarks.md`. Benchmark cold and warm launch, scrolling, search, time to first frame, idle and peak private memory, CPU, GPU, dropped frames, network stalls and seek latency against an existing 64-bit player. Record medians and tail latency.
- [ ] Rerun `cargo test -p rustfin --test performance`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement performance and reliability`.

### 18. Distribution and release gates

**Interface** — `validate_release(manifest: &ReleaseManifest) -> Result<()>`

- [ ] Add `tests/release.rs`. clean_install, upgrade_preserves_preferences, invalid_update_rejected and stock_server_only pass. Test without the optional feature compiled or configured. Document known gaps before tagging.
- [ ] Run `cargo test -p rustfin --test release` and confirm the test fails for the missing behavior.
- [ ] Implement in `packaging/windows/`, `docs/release.md`, `docs/support.md`. Package x64 dependencies, stable app identity, icons, taskbar integration, installer and portable build. Document licenses and redistribution obligations, signing, verified updates, rollback, profile migration and uninstall. Run a clean environment smoke test.
- [ ] Rerun `cargo test -p rustfin --test release`. Confirm the suite and applicable manual checks pass.
- [ ] Commit the reviewed files and required exports with the message `Implement distribution and release gates`.
