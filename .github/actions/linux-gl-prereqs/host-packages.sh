#!/usr/bin/env bash
# 输出本地构建前置安装命令，或核对当前 Linux 宿主能力。
set -euo pipefail

usage() {
  printf 'Usage: bash %s [--check | --install-command [DISTRO]]\n' "$0"
}

case "${1:---check}" in
  --check)
    (($# <= 1)) || { usage >&2; exit 2; }
    if [[ $(uname -sm) != 'Linux x86_64' ]]; then
      printf 'The managed Linux SDK requires Linux x86_64.\n' >&2
      exit 1
    fi

    status=0
    libc=$(getconf GNU_LIBC_VERSION 2>/dev/null || true)
    if [[ ! $libc =~ ^glibc\ ([0-9]+)\.([0-9]+) ]] ||
        ((BASH_REMATCH[1] < 2 || (BASH_REMATCH[1] == 2 && BASH_REMATCH[2] < 39))); then
      printf 'The native SDK requires glibc 2.39 or later (found %s).\n' "${libc:-unknown}" >&2
      status=1
    fi
    for tool in cc pkg-config wayland-scanner; do
      if ! command -v "$tool" >/dev/null; then
        printf 'Missing build tool: %s\n' "$tool" >&2
        status=1
      fi
    done
    if command -v pkg-config >/dev/null &&
        ! pkg-config --print-errors --exists gl xkbcommon wayland-client wayland-cursor wayland-protocols; then
      status=1
    fi
    if ((status == 0)); then
      printf 'Linux host build prerequisites found (%s).\n' "$libc"
    else
      printf 'Run bash %s --install-command for the package list.\n' "$0" >&2
    fi
    exit "$status"
    ;;
  --install-command)
    (($# <= 2)) || { usage >&2; exit 2; }
    if (($# == 2)); then
      distro=$2
    elif [[ -r /etc/os-release ]]; then
      # /etc/os-release 由系统提供，格式支持 shell 变量赋值。
      source /etc/os-release
      distro=${ID:-}
    else
      distro=
    fi
    ;;
  --help)
    usage
    exit 0
    ;;
  *)
    usage >&2
    exit 2
    ;;
esac

case "$distro" in
  debian|ubuntu)
    script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
    mapfile -t packages < "$script_dir/packages.txt"
    install=(sudo apt-get install gcc pkg-config "${packages[@]}")
    ;;
  fedora)
    install=(sudo dnf install gcc pkgconf-pkg-config libglvnd-devel libxkbcommon-devel
             wayland-devel wayland-protocols-devel)
    ;;
  arch)
    install=(sudo pacman -S --needed gcc pkgconf libglvnd libxkbcommon wayland wayland-protocols)
    ;;
  opensuse-tumbleweed)
    install=(sudo zypper install gcc pkg-config wayland-scanner 'pkgconfig(gl)' 'pkgconfig(xkbcommon)'
             'pkgconfig(wayland-client)' 'pkgconfig(wayland-cursor)' 'pkgconfig(wayland-protocols)')
    ;;
  *)
    printf 'Unsupported distribution ID %q. Supported IDs: debian, ubuntu, fedora, arch, opensuse-tumbleweed.\n' "$distro" >&2
    exit 2
    ;;
esac

printf '%q' "${install[0]}"
printf ' %q' "${install[@]:1}"
printf '\n'
