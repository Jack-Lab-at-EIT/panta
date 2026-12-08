#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
packages=()
while IFS= read -r package; do
  packages+=("$package")
done < "$script_dir/packages.txt"

missing_packages() {
  local package status
  for package in "${packages[@]}"; do
    status=''
    if ! status=$(dpkg-query -W -f='${db:Status-Status}' "$package" 2>/dev/null) ||
       [[ $status != installed ]]; then
      printf '%s\n' "$package"
    fi
  done
}

if [[ ${1:-} == --missing-packages ]]; then
  [[ $# == 1 ]] || exit 2
  missing_packages
  exit 0
fi
if (($# != 0)); then
  printf 'usage: %s [--missing-packages]\n' "$0" >&2
  exit 2
fi

missing=()
while IFS= read -r package; do
  missing+=("$package")
done < <(missing_packages)

if ((${#missing[@]} == 0)); then
  printf 'phase=precheck status=complete result=all-installed\n' >&2
  exit 0
fi

printf 'phase=precheck status=complete missing=%s\n' "${missing[*]}" >&2

temp_dir=$(mktemp -d /tmp/panta-apt.XXXXXX)
chmod 0755 "$temp_dir"
archives="$temp_dir/archives"
mkdir -p "$archives"
chmod 0755 "$archives"
cleanup() {
  local status=$?
  trap - EXIT
  sudo -n rm -rf -- "$temp_dir" >/dev/null 2>&1 || rm -rf -- "$temp_dir" >/dev/null 2>&1 || true
  exit "$status"
}
trap cleanup EXIT

runner_mirror_list=/etc/apt/apt-mirrors.txt
retry_mirror_list=

prefer_public_mirrors() {
  [[ ${RUNNER_ENVIRONMENT:-} == github-hosted && -r $runner_mirror_list ]] || return 0

  # Hosted runner 用 mirror+file 引用这份列表。仅保留已有的 Ubuntu 公共 HTTPS 镜像，
  # 以便在区域镜像超时后换用其他传输端点，同时保留相同的 APT 软件源和签名配置。
  local filtered="$temp_dir/public-mirrors.txt"
  if grep -E '^https://(archive|security)\.ubuntu\.com/ubuntu/?([[:space:]]|$)' "$runner_mirror_list" > "$filtered" &&
     chmod 0644 "$filtered"; then
    retry_mirror_list=$filtered
    printf 'phase=mirror-fallback status=selected mirror=ubuntu-public-https\n' >&2
  fi
}

apt_phase() {
  local phase=$1
  shift
  local status=0
  local -a command=(env \
    DEBIAN_FRONTEND=noninteractive \
    apt-get \
    -o "Dir::Cache::archives=$archives" \
    -o Acquire::http::Timeout=15 \
    -o Acquire::https::Timeout=15 \
    -o Acquire::Retries=1 \
    -o DPkg::Lock::Timeout=15 \
    "$@")

  if [[ -n $retry_mirror_list ]]; then
    # 私有挂载保留 mirror+file URI 对应的现有索引，且不会改写 runner 的镜像列表。
    # 位置参数由私有命名空间内的 Bash 展开。
    # shellcheck disable=SC2016
    command=(unshare --mount --propagation private -- bash -e -c '
      mount --bind -- "$1" "$2"
      shift 2
      exec "$@"
    ' bash "$retry_mirror_list" "$runner_mirror_list" "${command[@]}")
  fi

  printf 'phase=%s status=start\n' "$phase" >&2
  sudo -n timeout --signal=TERM --kill-after=5s 60s "${command[@]}" || status=$?
  printf 'phase=%s status=finish exit=%s\n' "$phase" "$status" >&2
  return "$status"
}

reset_archives() {
  sudo -n rm -rf -- "$archives"
  mkdir -p -- "$archives"
  chmod 0755 "$archives"
}

has_cache_files() {
  local file
  [[ -n ${PANTA_APT_DEB_CACHE:-} && -d ${PANTA_APT_DEB_CACHE:-} && ! -L ${PANTA_APT_DEB_CACHE:-} ]] || return 1
  for file in "$PANTA_APT_DEB_CACHE"/*.deb; do
    [[ -f $file && ! -L $file ]] && return 0
  done
  return 1
}

stage_cache_hits() {
  local plan_file=$1
  local line uri filename size checksum digest cached_file actual_hash temp_copy
  local -a fields
  local cache_hits=0

  while IFS= read -r line; do
    [[ $line == *".deb"* ]] || continue
    read -r -a fields <<< "$line"
    ((${#fields[@]} == 4)) || return 1
    uri=${fields[0]}
    filename=${fields[1]}
    size=${fields[2]}
    checksum=${fields[3]}
    [[ ${uri:0:1} == "'" && ${uri: -1} == "'" &&
       $filename =~ ^[A-Za-z0-9][A-Za-z0-9._+%~:-]*\.deb$ &&
       $size =~ ^[0-9]+$ && $checksum =~ ^SHA256:([0-9a-f]{64})$ ]] || return 1
    digest=${BASH_REMATCH[1]}
    cached_file="$PANTA_APT_DEB_CACHE/$digest.deb"
    [[ -f $cached_file && ! -L $cached_file ]] || continue
    temp_copy=$(mktemp "$archives/.cache-hit.XXXXXX") || continue
    if ! cp -- "$cached_file" "$temp_copy"; then
      rm -f -- "$temp_copy"
      continue
    fi
    # APT 2.7.14 会仅凭归档大小跳过下载；先按 URI SHA256 校验复制件，避免同尺寸篡改被接受。
    # 见 https://github.com/Debian/apt/blob/2.7.14/apt-pkg/acquire-item.cc#L3308-L3327。
    actual_hash=$(sha256sum -- "$temp_copy") || {
      rm -f -- "$temp_copy"
      continue
    }
    actual_hash=${actual_hash%% *}
    if [[ $actual_hash != "$digest" ]] || ! chmod 0644 "$temp_copy" ||
       ! mv -f -- "$temp_copy" "$archives/$filename"; then
      rm -f -- "$temp_copy"
      continue
    fi
    ((cache_hits += 1))
  done < "$plan_file"
  ((cache_hits > 0)) || return 1
  printf 'phase=cache-restore status=complete files-staged=%s\n' "$cache_hits" >&2
}

restore_cache() {
  has_cache_files || return 0
  local plan_file="$temp_dir/uri-plan.txt"
  if ! apt_phase cache-plan -o Acquire::ForceHash=SHA256 --print-uris install -y --no-install-recommends "${missing[@]}" > "$plan_file" ||
     ! stage_cache_hits "$plan_file"; then
    rm -f -- "$archives"/*.deb
    printf 'phase=cache-restore status=skipped reason=no-verified-hit-or-plan\n' >&2
  fi
}

restore_cache
if ! apt_phase download-first install --download-only -y --no-install-recommends "${missing[@]}"; then
  prefer_public_mirrors
  apt_phase refresh --error-on=any update
  reset_archives
  restore_cache
  apt_phase download-retry install --download-only -y --no-install-recommends "${missing[@]}"
fi

export_cache() {
  local file digest target temp_file existing_hash copied=0
  [[ ${PANTA_APT_SAVE_CACHE:-} == true && -n ${PANTA_APT_DEB_CACHE:-} ]] || return 0
  if [[ -e $PANTA_APT_DEB_CACHE && ( ! -d $PANTA_APT_DEB_CACHE || -L $PANTA_APT_DEB_CACHE ) ]]; then
    printf 'phase=cache-save status=skipped reason=invalid-cache-directory\n' >&2
    return 0
  fi
  if ! mkdir -p -- "$PANTA_APT_DEB_CACHE"; then
    printf 'phase=cache-save status=skipped reason=mkdir-failed\n' >&2
    return 0
  fi
  for file in "$archives"/*.deb; do
    [[ -f $file && ! -L $file ]] || continue
    temp_file=$(mktemp "$PANTA_APT_DEB_CACHE/.apt-cache.XXXXXX") || continue
    if ! cp -- "$file" "$temp_file"; then
      rm -f -- "$temp_file"
      continue
    fi
    digest=$(sha256sum -- "$temp_file") || {
      rm -f -- "$temp_file"
      continue
    }
    digest=${digest%% *}
    if [[ ! $digest =~ ^[0-9a-f]{64}$ ]]; then
      rm -f -- "$temp_file"
      continue
    fi
    target="$PANTA_APT_DEB_CACHE/$digest.deb"
    if [[ -d $target && ! -L $target ]]; then
      rm -f -- "$temp_file"
      continue
    fi
    if [[ -f $target && ! -L $target ]]; then
      existing_hash=$(sha256sum -- "$target") || existing_hash=''
      existing_hash=${existing_hash%% *}
      if [[ $existing_hash == "$digest" ]]; then
        rm -f -- "$temp_file"
        continue
      fi
    fi
    if [[ -L $target ]]; then
      rm -f -- "$target" || {
        rm -f -- "$temp_file"
        continue
      }
    fi
    if mv -f -- "$temp_file" "$target"; then
      ((copied += 1))
    else
      rm -f -- "$temp_file"
    fi
  done
  if ((copied > 0)); then
    if [[ -n ${GITHUB_OUTPUT:-} ]] && printf 'apt_cache_exported=true\n' >> "$GITHUB_OUTPUT"; then
      printf 'phase=cache-save status=complete files=%s\n' "$copied" >&2
    else
      printf 'phase=cache-save status=partial reason=output-unavailable\n' >&2
    fi
  else
    printf 'phase=cache-save status=skipped reason=no-new-archives\n' >&2
  fi
  return 0
}

export_cache
apt_phase install install --no-download -y --no-install-recommends "${missing[@]}"
