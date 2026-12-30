# Player acceptance and release checklist

[Roadmap](../README.md) · [Player tasks](player-plan.md)

## Test environment

Use a disposable, unmodified Jellyfin server with a synthetic catalog, two ordinary accounts with distinct permissions and a separate administrator. Start with the optional companion absent. Generate test media or use material authorized for testing. Keep original media, tokens and deployment configuration outside the repository.

## First playable demonstration

1. Start from a clean profile. Connect through a server URL with a base path and sign in as a member.
2. Browse a library and open a permitted episode. Confirm video, audio, seeking and a readable playback status.
3. Pause, seek and stop mid-episode. Confirm another Jellyfin client sees the new position within the server's resume rules.
4. Reopen Rustfin, select Continue Watching and resume. Enter fullscreen deliberately and navigate back to the windowed library.
5. Switch to a second account. Confirm the first account's cached posters, history and inaccessible media are absent. Verify access with a fresh playback attempt against the test server.

## Compatibility matrix

| Area | Checks | Pass condition |
|---|---|---|
| Connection | LAN, TLS, reverse proxy, expired session, unavailable server | Actionable errors, correct URL handling and no secrets in logs |
| Browsing | Empty, slow and large libraries, filtering, keyboard navigation, account changes | No stale results, focus loss or cross-account content |
| Video | H.264, HEVC, VP9, AV1, 1080p, 4K, HDR and SDR | Correct aspect and color on supported displays. Document all fallback decisions |
| Streaming | Direct play, remux, transcode, HLS, slow link, interruption, resume | Seek remains usable, progress is correct and no abandoned transcode sessions remain |
| Audio | Stereo, surround, passthrough, alternate language, commentary, device removal | Track selection persists as intended. No silent failure after device change |
| Captions | Embedded and external SRT, ASS styling, PGS, forced tracks, delay and burn-in | Captions remain synchronized after seek and track changes |
| Window | Fullscreen, Back, end-of-file, errors, restart, monitor removal, scaling | Home opens windowed. Only video can enter fullscreen. Controls stay reachable |
| Segments | All five types, missing, overlapping, zero-length, backward seek, post-credit scene | Each enabled marker triggers at most once per forward pass. No invented skip targets |
| Extended media | Albums, queues, TV guide, recordings and remote commands | Feature visibility and actions respect server capabilities and permissions |
| Packaging | Fresh install, taskbar icon, update, bad update, rollback and uninstall | Correct app identity, reversible upgrade and preserved user settings |

## Performance protocol

Use identical licensed samples, server conditions, decoder choices, output modes and cache limits for Rustfin and the reference client. Run five cold launches and five warm launches. Compare median ready time and time to first frame. Use a larger sample for percentile claims. Collect idle and peak process memory, CPU, GPU, buffering, dropped frames, seek latency and scrolling latency.

Repeat open, seek, stop and account switching. Complete a two-hour uninterrupted playback run and three full episodes. Investigate persistent growth across repeated cycles. Publish aggregate results with test methodology and generic workload classes only. Make no optimization claims until measurements support them.

## Release gate

- [ ] The base client installs and plays without the optional service, server extensions or administrative privileges.
- [ ] No reproducible crashes, cross-account leakage, persistent fullscreen outside playback or stale progress updates in the matrix.
- [ ] No unexplained regression in direct playback, output quality or resource use on comparable tests.
- [ ] Unverified codecs, platforms, display modes and remaining feature gaps are documented. Support reports have been checked for private data.
- [ ] Review licensing for Rustfin and all bundled components before distributing binaries. Verify release integrity, rollback and clean installation.
