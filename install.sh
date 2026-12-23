#!/usr/bin/env bash
# Sets up ArcGIS Pro on Linux:
#   curl -fsSL https://raw.githubusercontent.com/TheOnlyRealAgentP/arcgis-pro-linux-wine/main/install.sh | bash
# It gets the launcher from this project's newest release, checks it, and runs
# "arcgis-shell setup". Running it again updates the launcher or continues an
# interrupted setup. Options after "bash -s --" go to the setup.
set -euo pipefail

REPO=https://github.com/TheOnlyRealAgentP/arcgis-pro-linux-wine
FROM=${ARCGIS_SHELL_FROM:-$REPO/releases/latest/download} # tests use a fresh build
BIN="$HOME/.local/bin"

die() { printf '\n%s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }
# Can this session ask the user something, even when piped into bash?
can_ask() { { : </dev/tty; } 2>/dev/null; }

# Programs the setup uses, and libraries Wine loads at run time.
missing() {
  local item cache
  for item in curl tar xz zstd 7z sha256sum; do has "$item" || echo "$item"; done
  cache=$(PATH="$PATH:/sbin:/usr/sbin" ldconfig -p)
  for item in libfreetype.so.6 libfontconfig.so.1 libgnutls.so.30 libvulkan.so.1 libX11.so.6 libXext.so.6 \
    libXcomposite.so.1 libXcursor.so.1 libXi.so.6 libXrandr.so.2 libXrender.so.1 libXfixes.so.3 libXdamage.so.1; do
    grep -q "$item.*x86-64" <<<"$cache" || echo "$item"
  done
}

add_missing() {
  local want cmd answer
  want=$(missing)
  [ -n "$want" ] || return 0
  if has dnf; then
    cmd="sudo dnf install -y curl tar xz zstd coreutils /usr/bin/7z freetype fontconfig gnutls vulkan-loader"
    cmd+=" libX11 libXext libXcomposite libXcursor libXi libXrandr libXrender libXfixes libXdamage"
  elif has apt-get; then
    cmd="sudo apt-get update && sudo apt-get install -y curl tar xz-utils zstd coreutils p7zip-full libfreetype6 libfontconfig1"
    cmd+=" libgnutls30 libvulkan1 libx11-6 libxext6 libxcomposite1 libxcursor1 libxi6 libxrandr2 libxrender1 libxfixes3 libxdamage1"
  elif has pacman; then
    cmd="sudo pacman -S --needed --noconfirm curl tar xz zstd coreutils 7zip freetype2 fontconfig gnutls vulkan-icd-loader"
    cmd+=" libx11 libxext libxcomposite libxcursor libxi libxrandr libxrender libxfixes libxdamage"
  elif has zypper; then
    cmd="sudo zypper --non-interactive install curl tar xz zstd coreutils 7zip libfreetype6 fontconfig libgnutls30 libvulkan1"
    cmd+=" libX11-6 libXext6 libXcomposite1 libXcursor1 libXi6 libXrandr2 libXrender1 libXfixes3 libXdamage1"
  else
    die "Please install these with your package manager, then run this again:"$'\n'"$want"
  fi
  printf 'Some things are missing:\n%s\n\nThis installs them:\n  %s\n' "$want" "$cmd"
  can_ask || die "Run that command, then run this again."
  read -r -p "Run it now? Your system will ask for your password. [Y/n] " answer </dev/tty
  case "$answer" in [nN]*) die "Run that command yourself, then run this again." ;; esac
  bash -c "$cmd" </dev/tty
  want=$(missing)
  [ -z "$want" ] || die "Still missing:"$'\n'"$want"
}

# In a function so that a half-downloaded script does nothing.
main() {
  [ "$(id -u)" != 0 ] || die "Run this as your normal user, without sudo."
  [ "$(uname -sm)" = "Linux x86_64" ] || die "ArcGIS Pro needs 64-bit Linux on an Intel or AMD processor."
  add_missing
  local file
  temp=$(mktemp -d) # not local: the cleanup below runs after this function
  trap 'rm -rf -- "${temp:?}"' EXIT
  echo "Getting the launcher..."
  for file in arcgis-shell SHA256SUMS; do
    curl -fsSL --retry 4 -o "$temp/$file" "$FROM/$file" ||
      die "Could not download the launcher. Check your internet connection and try again."
  done
  (cd "$temp" && sha256sum --quiet -c SHA256SUMS) || die "The download was damaged. Try again."
  mkdir -p "$BIN"
  # Replaced by rename, so a launcher that is running keeps working.
  install -m755 "$temp/arcgis-shell" "$BIN/.arcgis-shell.new"
  mv -f "$BIN/.arcgis-shell.new" "$BIN/arcgis-shell"
  if can_ask; then "$BIN/arcgis-shell" setup "$@" </dev/tty; else "$BIN/arcgis-shell" setup "$@"; fi
  case ":$PATH:" in *":$BIN:"*) ;; *) printf '\nTo use the arcgis-shell command, add %s to your PATH, or log out and in.\n' "$BIN" ;; esac
}
main "$@"
