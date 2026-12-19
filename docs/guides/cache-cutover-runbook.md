# Distributed cache cutover and rollback

This procedure introduces PostgreSQL cache epochs and revocation enforcement. It requires a brief traffic drain for authentication and revoking writes. It does not promise a zero-downtime binary cutover.

Supply deployment-specific executable probe files to `scripts/cache-cutover-gate.sh`. Each drain probe prints one `field=value` line per required field, using non-negative decimal integers. A complete all-zero sample with exit 0 passes if the gate validates it before the deadline. Exit 1 or a positive field keeps polling until the deadline (exit 1). Missing, duplicate, unexpected, or malformed evidence aborts immediately with exit 2. A probe can also report an execution error with exit 2 or higher. Set `CACHE_CUTOVER_TIMEOUT_SECS` and `CACHE_CUTOVER_POLL_SECS` to decimal integers from 1 to 999999999 without leading zeros. GNU `timeout` bounds each probe using the remaining budget in milliseconds.

- Cutover and re-upgrade call `CACHE_CUTOVER_DRAIN_PROBE --mode <cutover|reupgrade> --target-pool legacy`. Report `legacy_ingress_active` from the routing control plane, `legacy_nodes` from the running process inventory, and `legacy_in_flight` and `legacy_revoking_writes` from the legacy pool's request and write tracking. Keep ingress paused through the transition.
- Emergency downgrade first calls `CACHE_CUTOVER_SET_BYPASS --v2-read-enabled false`, then independently calls `CACHE_CUTOVER_NEW_POOL_DRAIN_PROBE --mode emergency-downgrade --target-pool post-0006`. Report `new_pool_writes_active` and `new_pool_in_flight_writes` from the post-0006 routing and write tracking. The gate checks the outbox and invokes cleanup only after this pool has drained.
- The outbox probe returns the exact `session_revocation_outbox` row count. Cleanup probes receive a rebuildable-key allowlist and must preserve `rhenium:auth:*`, `rhenium:judge:*`, and `rhenium:submission:*`.

## Cutover

1. Apply `db/migrations/0006_cache_version_epochs.sql`. This additive migration creates and seeds the epoch ledger and creates the revocation outbox.
2. Start the post-0006 API pool with `CACHE_V2_READ_ENABLED=false`, verify every node is ready, and keep ingress at zero for that pool. Authentication and session-epoch enforcement remain enabled.
3. Pause or queue traffic and run `cache-cutover-gate.sh cutover`. The command waits for legacy ingress to stop, all legacy processes to exit, and legacy logins and revoking writes to drain. A timeout exits nonzero and aborts the cutover. Do not allow a first `user_session` increment while legacy work remains in flight.
4. After the gate passes, route all ingress to the post-0006 pool with cache reads still bypassed. The new pool can now begin advancing `user_session` epochs.
5. Enable `CACHE_V2_READ_ENABLED=true` across the post-0006 pool after the new pool serves all traffic.

## Routine rollback

Run `cache-cutover-gate.sh rollback` to set `CACHE_V2_READ_ENABLED=false` even when the revocation outbox has pending entries. Rebuildable reads go directly to PostgreSQL. Session-epoch authentication, protected login issuance, and revocation outbox processing stay active.

## Emergency downgrade to a pre-0006 binary

1. Open a maintenance window and pause or queue ingress traffic to the post-0006 pool through the transition.
2. Run `cache-cutover-gate.sh emergency-downgrade`. The command applies bypass, checks post-0006 write drain, and requires an empty revocation outbox in that order.
3. The cleanup probe removes rebuildable cache keys only and preserves the authentication, judging, and submission prefixes listed above.
4. Route traffic to pre-0006 binaries only after the gate and cleanup complete.

## Re-upgrade after a pre-0006 pool served logins

1. Drain the pre-0006 pool and keep traffic paused.
2. Run `cache-cutover-gate.sh reupgrade`. After the drain and empty-outbox checks pass, its probe purges `rhenium:cache:v2:*`, advances singleton epochs, and conditionally removes legacy sessions with no epoch only for users whose authoritative `user_session` epoch is at least 1.
3. Require affected users to log in again, then route traffic to the post-0006 pool. Never accept an unversioned session for a user with a positive authoritative session epoch.

The emergency downgrade and re-upgrade probes must implement the stated key-level conditions atomically and against the authoritative PostgreSQL primary and Redis instance. Their deployment implementation is supplied by the operator. `scripts/cache-cutover-gate.sh` validates probe ordering, drain timeouts, and the empty-outbox gate without embedding service credentials or connecting to a host service.
