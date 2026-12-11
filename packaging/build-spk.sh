#!/bin/sh
# Builds the DSM package (noarch: one program per processor inside).
#
#   packaging/build-spk.sh BIN_DIR [OUT_DIR] [BUILD]
#
# BIN_DIR holds ncmanager-x86_64, ncmanager-aarch64 and ncmanager-armv7
# (static musl builds). The UI must be built first (npm run build).
# With SIGN_KEY (an ECDSA P-256 private key in PEM) every program gets a
# detached signature, so a running root helper trusts package updates.
set -eu

bins=${1:?folder with ncmanager-x86_64, ncmanager-aarch64, ncmanager-armv7}
out=${2:-dist}
build=${3:-0001}
case "$build" in *[!0-9]* | '') echo "the build is a number" >&2; exit 2 ;; esac
root=$(cd "$(dirname "$0")/.." && pwd)
src="$root/packaging/synology"
ui="$root/ui/app/dist"
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml")
[ -f "$ui/index.html" ] || { echo "build the UI first (npm run build)" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

target="$work/target"
mkdir -p "$target/bin" "$target/ui"
for arch in x86_64 aarch64 armv7; do
  [ -f "$bins/ncmanager-$arch" ] || { echo "missing $bins/ncmanager-$arch" >&2; exit 1; }
  install -m0755 "$bins/ncmanager-$arch" "$target/bin/ncmanager-$arch"
  if [ -n "${SIGN_KEY:-}" ]; then
    openssl dgst -sha256 -sign "$SIGN_KEY" -out "$target/bin/ncmanager-$arch.sig" "$target/bin/ncmanager-$arch"
    openssl ec -in "$SIGN_KEY" -pubout -out "$work/pub.pem" 2>/dev/null
    openssl dgst -sha256 -verify "$work/pub.pem" -signature "$target/bin/ncmanager-$arch.sig" "$target/bin/ncmanager-$arch" >/dev/null
  fi
done
cp -R "$ui/." "$target/ui/"
cp -R "$src/ui/." "$target/ui/"
find "$target" -type d -exec chmod 0755 {} +
find "$target/ui" -type f -exec chmod 0644 {} +
chmod 0755 "$target/ui/api.cgi"
install -m0644 "$root/LICENSE" "$target/LICENSE"

spk="$work/spk"
mkdir -p "$spk"
tar --owner=0 --group=0 --numeric-owner --sort=name --mtime=@0 -C "$target" -czf "$spk/package.tgz" .
cp -R "$src/conf" "$src/scripts" "$spk/"
chmod 0755 "$spk/scripts/"*
chmod 0644 "$spk/conf/"*
install -m0644 "$src/PACKAGE_ICON.PNG" "$src/PACKAGE_ICON_256.PNG" "$spk/"

description() { tr -d '\n"' <"$src/descriptions/$1.txt"; }
cat >"$spk/INFO" <<INFO
package="NCManager"
version="${version}-${build}"
os_min_ver="7.2-64570"
displayname="Manager for Nextcloud"
description="$(description enu)"
description_enu="$(description enu)"
description_ger="$(description ger)"
maintainer="SoulInfernoDE"
maintainer_url="https://github.com/SoulInfernoDE/synology-nextcloud-manager"
support_url="https://github.com/SoulInfernoDE/synology-nextcloud-manager/issues"
arch="noarch"
thirdparty="yes"
beta="yes"
dsmuidir="ui"
dsmappname="SYNO.SDS.NCManager.Application"
ctl_stop="yes"
startable="yes"
silent_upgrade="yes"
support_center="no"
checksum="$(md5sum "$spk/package.tgz" | cut -d' ' -f1)"
INFO

mkdir -p "$out"
file="$out/NCManager-${version}-${build}-noarch.spk"
tar --owner=0 --group=0 --numeric-owner --sort=name --mtime=@0 -C "$spk" \
  -cf "$file" INFO package.tgz conf scripts PACKAGE_ICON.PNG PACKAGE_ICON_256.PNG
echo "$file"
