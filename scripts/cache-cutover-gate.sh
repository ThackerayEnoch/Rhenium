#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: cache-cutover-gate.sh {cutover|rollback|emergency-downgrade|reupgrade}

Required executable probes are supplied through environment variables:
  CACHE_CUTOVER_DRAIN_PROBE       Report legacy ingress, nodes, logins and revoking writes.
  CACHE_CUTOVER_NEW_POOL_DRAIN_PROBE
                                  Report post-0006 write ingress and in-flight writes.
  CACHE_CUTOVER_OUTBOX_PROBE      Print the session_revocation_outbox row count.
  CACHE_CUTOVER_SET_BYPASS        Apply CACHE_V2_READ_ENABLED=false on the API pool.
  CACHE_CUTOVER_CLEANUP_PROBE     Delete rebuildable cache keys only.
  CACHE_CUTOVER_REUPGRADE_PROBE   Purge v2 keys, advance singleton epochs, and
                                  conditionally remove unversioned sessions for
                                  users whose PostgreSQL user_session epoch >= 1.
  CACHE_CUTOVER_TIMEOUT_SECS      Drain deadline, defaults to 300 seconds.
  CACHE_CUTOVER_POLL_SECS         Probe interval, defaults to 1 second.

Use cutover after applying migration 0006 and preparing the new pool with reads
bypassed. Pause ingress before running the gate. It aborts if work fails to drain.
EOF
}

check_probe() {
  local probe="$1"
  if [[ ! -f "$probe" || ! -x "$probe" ]]; then
    printf 'Required probe must be an executable file: %s\n' "$probe" >&2
    return 2
  fi
}

run_probe() {
  local probe="$1"
  shift
  check_probe "$probe" || return
  [[ "$probe" == */* ]] || probe="./$probe"
  "$probe" "$@"
}

wait_for_drain() (
  local mode=$1 pool=$2 probe=$3
  shift 3
  local budget=${CACHE_CUTOVER_TIMEOUT_SECS-300}
  local interval=${CACHE_CUTOVER_POLL_SECS-1}
  if [[ ! "$budget" =~ ^[1-9][0-9]{0,8}$ || ! "$interval" =~ ^[1-9][0-9]{0,8}$ ]]; then
    printf 'CACHE_CUTOVER_TIMEOUT_SECS and CACHE_CUTOVER_POLL_SECS must be integers from 1 to 999999999.\n' >&2
    return 2
  fi
  check_probe "$probe" || return
  [[ "$probe" == */* ]] || probe="./$probe"
  local output
  output=$(mktemp) || return 2
  trap 'rm -f -- "$output"' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM

  local now_ms deadline_ms rem_ms rem_secs sleep_ms status active line field evidence
  now_ms=$(date +%s%3N) || return 2
  deadline_ms=$((now_ms + budget * 1000))
  local -A counts
  while true; do
    now_ms=$(date +%s%3N) || return 2
    rem_ms=$((deadline_ms - now_ms))
    if ((rem_ms <= 0)); then break; fi
    printf -v rem_secs '%d.%03ds' "$((rem_ms / 1000))" "$((rem_ms % 1000))"
    status=0
    timeout --kill-after=1s "$rem_secs" "$probe" --mode "$mode" --target-pool "$pool" >"$output" || status=$?
    case "$status" in
      0|1) ;;
      124|137) break ;;
      *) printf 'Drain probe failed with status %s.\n' "$status" >&2; return "$status" ;;
    esac

    counts=()
    active=$status
    # A successful NUL-delimited read means stdout contains a NUL and is not text.
    if IFS= read -r -d '' evidence <"$output"; then
      printf 'Invalid drain evidence for pool %s.\n' "$pool" >&2
      return 2
    fi
    while IFS= read -r line || [[ -n "$line" ]]; do
      if [[ ! "$line" =~ ^([a-z_]+)=([0-9]+)$ ]]; then
        printf 'Invalid drain evidence for pool %s.\n' "$pool" >&2
        return 2
      fi
      field=${BASH_REMATCH[1]}
      if [[ ${counts[$field]+present} ]]; then
        printf 'Duplicate drain field %s for pool %s.\n' "$field" "$pool" >&2
        return 2
      fi
      counts[$field]=${BASH_REMATCH[2]}
      if [[ "${BASH_REMATCH[2]}" == *[1-9]* ]]; then active=1; fi
    done <"$output"
    if (( ${#counts[@]} != $# )); then
      printf 'Drain evidence for pool %s must contain exactly %s fields.\n' "$pool" "$#" >&2
      return 2
    fi
    for field do
      if [[ ! ${counts[$field]+present} ]]; then
        printf 'Missing drain field %s for pool %s.\n' "$field" "$pool" >&2
        return 2
      fi
    done
    now_ms=$(date +%s%3N) || return 2
    rem_ms=$((deadline_ms - now_ms))
    if ((rem_ms <= 0)); then break; fi
    if ((active == 0)); then
      printf 'Pool %s drained.\n' "$pool"
      return 0
    fi
    sleep_ms=$((interval * 1000 < rem_ms ? interval * 1000 : rem_ms))
    sleep "$(printf '%d.%03ds' "$((sleep_ms / 1000))" "$((sleep_ms % 1000))")"
  done
  printf 'Cutover aborted: drain deadline expired for pool %s.\n' "$pool" >&2
  return 1
)

wait_for_legacy_drain() {
  wait_for_drain "$1" legacy "${CACHE_CUTOVER_DRAIN_PROBE:-}" \
    legacy_ingress_active legacy_nodes legacy_in_flight legacy_revoking_writes
}

require_empty_outbox() {
  local pending
  pending=$(run_probe "${CACHE_CUTOVER_OUTBOX_PROBE:-}") || return
  if [[ ! "$pending" =~ ^[0-9]+$ || "$pending" != 0 ]]; then
    printf 'Gate aborted: session_revocation_outbox has %s pending rows.\n' "$pending" >&2
    return 1
  fi
}

cleanup_rebuildable_keys() {
  run_probe "${CACHE_CUTOVER_CLEANUP_PROBE:-}" \
    --delete-rebuildable-only \
    --allow-pattern 'rhenium:cache:v2:*' \
    --allow-pattern 'rhenium:user:profile:*' \
    --allow-pattern 'rhenium:user:stats:*' \
    --allow-pattern 'rhenium:user:rank:page:*' \
    --allow-pattern 'rhenium:notice:info:*' \
    --allow-pattern 'rhenium:notice:list' \
    --allow-pattern 'rhenium:problem:languages:all' \
    --allow-pattern 'rhenium:problem:*:judge:v*' \
    --allow-pattern 'rhenium:problem:*:testcase:v*' \
    --allow-pattern 'rhenium:contest:*:rank' \
    --allow-pattern 'rhenium:contest:*:info' \
    --allow-pattern 'rhenium:contest:*:problem:*:limits' \
    --allow-pattern 'rhenium:system:config:public' \
    --allow-pattern 'rhenium:file:img:*' \
    --preserve-prefix 'rhenium:auth:*' \
    --preserve-prefix 'rhenium:judge:*' \
    --preserve-prefix 'rhenium:submission:*'
}

case "${1:-}" in
  cutover)
    wait_for_legacy_drain cutover
    printf 'Cutover gate passed. Route all ingress to the post-0006 pool before enabling epoch writes.\n'
    ;;
  rollback)
    run_probe "${CACHE_CUTOVER_SET_BYPASS:-}" --v2-read-enabled false
    printf 'Routine rollback keeps session epoch enforcement and outbox draining active.\n'
    ;;
  emergency-downgrade)
    run_probe "${CACHE_CUTOVER_SET_BYPASS:-}" --v2-read-enabled false
    wait_for_drain emergency-downgrade post-0006 "${CACHE_CUTOVER_NEW_POOL_DRAIN_PROBE:-}" \
      new_pool_writes_active new_pool_in_flight_writes
    require_empty_outbox
    cleanup_rebuildable_keys
    printf 'Emergency downgrade checks passed. Route traffic only after cleanup completes.\n'
    ;;
  reupgrade)
    wait_for_legacy_drain reupgrade
    require_empty_outbox
    run_probe "${CACHE_CUTOVER_REUPGRADE_PROBE:-}" \
      --purge-prefix 'rhenium:cache:v2:*' \
      --advance-singleton-epochs \
      --evict-unversioned-session-when-user-session-epoch-at-least 1
    printf 'Re-upgrade checks passed. Legacy unversioned sessions require clean login.\n'
    ;;
  -h|--help)
    usage
    ;;
  *)
    usage >&2
    exit 2
    ;;
esac
