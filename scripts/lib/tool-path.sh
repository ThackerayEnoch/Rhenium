#!/usr/bin/env bash

# Ensure Rust (cargo/rustup) and Node/pnpm tools are discoverable even when invoked
# from non-login shells, make targets, or environments with a custom HOME/CARGO_HOME.
rhenium_init_tool_path() {
  local passwd_home=''
  if command -v getent >/dev/null 2>&1; then
    passwd_home="$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f6 || true)"
  fi

  if [[ -z "${CARGO_HOME:-}" ]]; then
    if [[ -n "${HOME:-}" && -d "$HOME/.cargo" ]]; then
      export CARGO_HOME="$HOME/.cargo"
    elif [[ -n "$passwd_home" && -d "$passwd_home/.cargo" ]]; then
      export CARGO_HOME="$passwd_home/.cargo"
    fi
  fi

  if [[ -z "${RUSTUP_HOME:-}" ]]; then
    if [[ -n "${HOME:-}" && -d "$HOME/.rustup" ]]; then
      export RUSTUP_HOME="$HOME/.rustup"
    elif [[ -n "$passwd_home" && -d "$passwd_home/.rustup" ]]; then
      export RUSTUP_HOME="$passwd_home/.rustup"
    fi
  fi

  local -a env_candidates=()
  [[ -n "${CARGO_HOME:-}" ]] && env_candidates+=("$CARGO_HOME/env")
  [[ -n "${HOME:-}" ]] && env_candidates+=("$HOME/.cargo/env")
  [[ -n "$passwd_home" && "$passwd_home" != "${HOME:-}" ]] && env_candidates+=("$passwd_home/.cargo/env")

  local env_file=''
  for env_file in "${env_candidates[@]}"; do
    if [[ -r "$env_file" ]]; then
      # shellcheck disable=SC1090
      . "$env_file"
      break
    fi
  done

  local -a bin_candidates=()
  [[ -n "${CARGO_HOME:-}" ]] && bin_candidates+=("$CARGO_HOME/bin")
  [[ -n "${HOME:-}" ]] && bin_candidates+=(
    "$HOME/.cargo/bin"
    "$HOME/.local/share/pnpm/bin"
    "$HOME/.local/share/pnpm"
    "$HOME/.local/bin"
  )
  if [[ -n "$passwd_home" && "$passwd_home" != "${HOME:-}" ]]; then
    bin_candidates+=(
      "$passwd_home/.cargo/bin"
      "$passwd_home/.local/share/pnpm/bin"
      "$passwd_home/.local/share/pnpm"
      "$passwd_home/.local/bin"
    )
  fi
  [[ -n "${PNPM_HOME:-}" ]] && bin_candidates+=("$PNPM_HOME/bin" "$PNPM_HOME")
  bin_candidates+=("/usr/local/cargo/bin" "/home/linuxbrew/.linuxbrew/bin")

  local tool_bin=''
  for tool_bin in "${bin_candidates[@]}"; do
    if [[ -d "$tool_bin" && ":$PATH:" != *":$tool_bin:"* ]]; then
      PATH="$tool_bin:$PATH"
    fi
  done
  export PATH
  hash -r 2>/dev/null || true
}

rhenium_require_cargo() {
  if command -v cargo >/dev/null 2>&1; then
    return 0
  fi
  printf '未找到 cargo 命令（已检索 PATH=%s, HOME=%s, CARGO_HOME=%s）。请确认已安装 Rust 工具链或配置 CARGO_HOME。\n' \
    "${PATH:-}" "${HOME:-}" "${CARGO_HOME:-}" >&2
  return 127
}
