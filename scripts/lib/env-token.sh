#!/usr/bin/env bash

rhenium_ensure_judger_internal_token() (
  set +x
  set -o pipefail
  local env_file="${1:?environment file path is required}"
  local template_file="${2:?environment template path is required}"
  local input="$env_file"
  if [[ ! -f "$env_file" ]]; then
    input="$template_file"
  fi

  if [[ ${JUDGER_INTERNAL_TOKEN+x} && -z "${JUDGER_INTERNAL_TOKEN//[[:space:]]/}" ]]; then
    printf 'Warning: empty JUDGER_INTERNAL_TOKEN in the shell overrides .env. Unset it or set a non-empty value.\n' >&2
  fi

  local assignment='^[[:space:]]*(export[[:space:]]+)?JUDGER_INTERNAL_TOKEN[[:space:]]*=(.*)$'
  local empty='^[[:space:]]*(#.*)?$'
  local placeholder='^[[:space:]]*change_me_judger_internal_token([[:space:]]+#.*|[[:space:]]*)$'
  local quoted_empty="^[[:space:]]*(\"[[:space:]]*\"|'[[:space:]]*')([[:space:]]+#.*|[[:space:]]*)$"
  local quoted_placeholder="^[[:space:]]*(\"[[:space:]]*change_me_judger_internal_token[[:space:]]*\"|'[[:space:]]*change_me_judger_internal_token[[:space:]]*')([[:space:]]+#.*|[[:space:]]*)$"
  local line value newline first=0 custom=0 count=0 index=0
  local -a lines=() endings=() token_lines=()
  while :; do
    newline=$'\n'
    if ! IFS= read -r line; then
      [[ -n "$line" ]] || break
      newline=''
    fi
    index=$((index + 1))
    lines[index]="$line"
    endings[index]="$newline"
    if [[ "$line" =~ $assignment ]]; then
      value="${BASH_REMATCH[2]}"
      value="${value#"${value%%[![:space:]]*}"}"
      value="${value%"${value##*[![:space:]]}"}"
      [[ "${value}" == \#* ]] && value=''
      token_lines[index]=1
      count=$((count + 1))
      if (( first == 0 )); then
        first=$index
      fi
      if (( custom == 0 )) &&
        [[ ! "$value" =~ $empty && ! "$value" =~ $quoted_empty &&
           ! "$value" =~ $placeholder && ! "$value" =~ $quoted_placeholder ]]; then
        custom=$index
      fi
    fi
  done <"$input" || return 1

  if [[ "$input" == "$env_file" ]] && (( count == 1 && custom != 0 )); then
    return 0
  fi

  local replacement='' tmp_file
  if (( custom == 0 )); then
    replacement="$(od -An -N32 -tx1 /dev/urandom | tr -d '[:space:]')" || return 1
    [[ "$replacement" =~ ^[0-9a-f]{64}$ ]] || return 1
  fi
  tmp_file="$(mktemp -- "${env_file}.tmp.XXXXXX")" || return 1
  trap 'rm -f -- "$tmp_file"' EXIT
  {
    local i
    for ((i = 1; i <= index; i++)); do
      if [[ -z "${token_lines[i]:-}" ]] || (( i == custom )); then
        printf '%s%s' "${lines[i]}" "${endings[i]}" || return 1
      elif (( custom == 0 && i == first )); then
        printf 'JUDGER_INTERNAL_TOKEN=%s%s' "$replacement" "${endings[i]}" || return 1
      fi
    done
    if (( first == 0 )); then
      if (( index > 0 )) && [[ -z "${endings[index]}" ]]; then
        printf '\n' || return 1
      fi
      printf 'JUDGER_INTERNAL_TOKEN=%s\n' "$replacement" || return 1
    fi
  } >"$tmp_file" || return 1
  mv -- "$tmp_file" "$env_file"
)
