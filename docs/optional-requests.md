# Optional companion • Private requests and shared storage

[Desktop roadmap](../README.md) · [Architecture](design.md)

**Priority** — Secondary, independently deployable feature. It never blocks the desktop player release. When the companion is absent, hide the request UI and make no companion network calls. If the service goes offline, Jellyfin browsing and playback continue normally.

## User experience

Members browse their own Jellyfin libraries. A separate discovery screen shows public catalog metadata and a Request button, including for media already stored on the server. Only the member's own requests and status appear. Never disclose other requesters or shared storage paths.

| Scenario | Expected behavior |
|---|---|
| Existing movie | After approval, hardlink it into the member's private library. Submit zero downloads. |
| Another member requests the same title | Create an independent grant. Reuse the same source file. |
| Download already in progress | Join the pending job. Grant each authorized member access when the import completes. |
| Partial season | Link approved existing episodes and queue only the missing authorized episodes. |
| Removal | Revoke only that member's grant. Preserve the master and all other members' libraries. |

## Service boundaries

Use an independent Rust service with a transactional database and a durable worker queue. Jellyfin authenticates users and enforces actual library access across clients. The companion owns grants. A request provider such as Seerr can manage acquisitions. Sonarr and Radarr can provide import status. Their availability flags never determine who has permission.

Keep administrative credentials on the server. Derive the caller from a verified session. Use stable server and user IDs, canonical title IDs and aliases, separate movie and TV namespaces, explicit season scopes and a grant generation for revocation. Keep a unique active acquisition per canonical unit and quality policy. Record external IDs and reconcile uncertain submissions before retrying.

## Implementation sequence

| Stage | Feature set | Demonstration |
|---|---|---|
| A · Request decisions | Offline fixtures, approved and pending grants, existing, missing and in-progress decisions, retries and overlapping scopes | Two concurrent requests yield two grants and at most one acquisition. Unknown inventory never starts a duplicate |
| B · Shared storage | Validate roots, match by provider ID, hardlink authorized assets, include approved sidecars, reconcile upgrades and removals | Three paths share one file identity. Revoking one member preserves the other two paths |
| C · Server integration | Per-user movie and TV libraries, Jellyfin policies, membership enforcement, import events, scan batching and polling fallback | Two approved members can play. An unrelated account cannot find or stream the item through an ordinary Jellyfin client |
| D · Optional UI | Discover, request, select seasons, track approval, partial availability, play, remove and retry | Turning off the integration leaves the base player functional |
| E · Deployment | Dry-run inventory, explicit account mapping, policy diff, pilot, recovery rehearsal and opt-in deployment | One writer, no unexpected permissions and a tested rollback |

## Acceptance checklist

- [ ] Persist grants and work atomically. Repeated submissions, overlapping season requests and a restart after upstream acceptance cause no additional acquisitions.
- [ ] Apply the same policy during initial linking and every repair. Season-only access stays narrow. New episodes of approved seasons appear automatically. New seasons require a whole-series grant or a new request.
- [ ] Verify device and inode on a supported filesystem. Reject cross-volume links, path traversal, symlinks and unmanaged collisions. Replace only verified managed destinations after a source upgrade. A same-size replacement can still be a different file.
- [ ] Enforce revocation before stale events can recreate links. Check direct playback, collections, search, account switching and watch history. Never unmonitor or delete shared media because a member removes a request.
- [ ] Test with synthetic accounts before deployment. Compare proposed changes in read-only mode, snapshot policies and grants, pause conflicting writers, pilot isolated accounts and restore safely on failure. Preserve new revocations across rollback.

## Proposed API

| Endpoint | Behavior |
|---|---|
| GET /v1/discover | Catalog metadata plus the caller's request status |
| POST /v1/requests | Idempotent title and scope request using the verified member identity |
| GET /v1/requests | Only the caller's requests and authorized playback IDs |
| DELETE /v1/requests/{id} | Revoke only an owned grant and report pending cleanup |
| POST /v1/admin/requests/{id}/decision | Apply approval policy and audit administrative decisions |

The companion needs a separate implementation review before development. No live infrastructure details belong in public fixtures or documentation.
