#!/bin/sh
# Installs the `tegas` command from a GitHub release, after checking its SHA-256
# sum against the SHA256SUMS file of that release. It never asks for sudo.
#
#   TEGAS_VERSION  the release, such as v0.2.0 (default: the latest)
#   TEGAS_BIN      the folder to install into (default: ~/.local/bin)
#
# Everything is in a function that the last line calls, so that a download that
# was cut off runs nothing.

main() {
  set -eu
  help=https://github.com/straventa/tegas#install

  command -v curl >/dev/null 2>&1 || fail "curl was not found. Install it, or download by hand: $help"
  if command -v sha256sum >/dev/null 2>&1; then
    sum=sha256sum
  elif command -v shasum >/dev/null 2>&1; then
    sum='shasum -a 256'
  else
    fail "sha256sum or shasum was not found, so the download cannot be checked"
  fi

  exe=
  case $(uname -s) in
    Linux) os=linux ;;
    Darwin) os=macos ;;
    MINGW* | MSYS*) os=windows exe=.exe ;; # Git Bash, for the GitHub Action
    *) fail "there is no program for $(uname -s). See $help" ;;
  esac
  case $(uname -m) in
    x86_64 | amd64) arch=x86_64 ;;
    arm64 | aarch64) arch=arm64 ;;
    *) fail "there is no program for the processor $(uname -m). See $help" ;;
  esac
  [ "$os-$arch" != windows-arm64 ] || fail "there is no program for Windows on arm64. See $help"
  name=tegas-$os-$arch$exe

  releases=https://github.com/straventa/tegas/releases
  protocols='=https'
  if [ -n "${TEGAS_DOWNLOAD_URL:-}" ]; then
    # For tests: another place that holds the files of a release.
    url=$TEGAS_DOWNLOAD_URL
    protocols='=https,http,file'
  elif [ -n "${TEGAS_VERSION:-}" ]; then
    url=$releases/download/v${TEGAS_VERSION#v}
  else
    url=$releases/latest/download
  fi
  bin=${TEGAS_BIN:-${HOME:?HOME is not set, so set TEGAS_BIN}/.local/bin}

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  fetch SHA256SUMS
  fetch "$name"
  want=$(awk -v name="$name" '$2 == name || $2 == "*" name { print $1 }' "$tmp/SHA256SUMS")
  [ -n "$want" ] || fail "SHA256SUMS of the release does not list $name"
  got=$($sum <"$tmp/$name" | awk '{ print $1 }')
  [ "$got" = "$want" ] || fail "the SHA-256 sum of $name is wrong, so nothing was installed. Try again, and report it if it happens twice"

  mkdir -p "$bin"
  # Beside the target first, so that a running or half written file is never left.
  cp "$tmp/$name" "$bin/.tegas-new$exe"
  chmod 755 "$bin/.tegas-new$exe"
  mv -f "$bin/.tegas-new$exe" "$bin/tegas$exe"
  echo "installed $("$bin/tegas$exe" --version) as $bin/tegas$exe"
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) printf '%s is not in PATH. Add this line to the profile of your shell:\n  export PATH="%s:$PATH"\n' "$bin" "$bin" ;;
  esac
}

fail() {
  printf 'tegas install: %s\n' "$*" >&2
  exit 1
}

fetch() {
  curl --proto "$protocols" --tlsv1.2 --fail --silent --show-error --location --retry 3 \
    -o "$tmp/$1" "$url/$1" || fail "cannot download $url/$1"
}

main "$@"
