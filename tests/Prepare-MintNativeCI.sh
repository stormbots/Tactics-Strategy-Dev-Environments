#!/usr/bin/env bash
# Build an actual Mint userland from its signed official ISO, never relabel Ubuntu.
set -Eeuo pipefail
[[ "${GITHUB_ACTIONS:-}" == true && -n "${RUNNER_TEMP:-}" ]] || exit 1
root="$RUNNER_TEMP/sde-mint-native-image"
mkdir -p "$root/gpg"
chmod 0700 "$root/gpg"
iso=linuxmint-22.3-xfce-64bit.iso
# Listed upstream mirror; all metadata remains signature-verified and the ISO
# hash pinned. Bounds apply only to downloads, never to native package processes.
# https://linuxmint.com/edition.php?id=327
# Both fixed sources are listed on the edition page above. Failover changes
# transport only; signature, signer and exact ISO hash checks below stay mandatory.
bases=(https://mirror.fcix.net/linuxmint-images/stable/22.3
       https://pub.linuxmint.io/stable/22.3)
fetch() {
  curl --fail --location --proto '=https' --proto-redir '=https' \
    --connect-timeout 20 --max-time "$3" \
    --retry 0 --speed-limit 262144 --speed-time 60 \
    "$1" -o "$2"
}
metadata_received=false
for base in "${bases[@]}"; do
  if fetch "$base/sha256sum.txt" "$root/sha256sum.txt" 60 &&
     fetch "$base/sha256sum.txt.gpg" "$root/sha256sum.txt.gpg" 60; then
    metadata_received=true
    break
  fi
done
[[ "$metadata_received" == true ]]
gpg --batch --homedir "$root/gpg" --import tests/fixtures/linuxmint-iso-signing.asc
gpg --batch --homedir "$root/gpg" --with-colons --fingerprint | grep -q '^fpr:::::::::27DEB15644C6B3CF3BD7D291300F846BA25BAE09:'
gpg --batch --homedir "$root/gpg" --verify "$root/sha256sum.txt.gpg" "$root/sha256sum.txt"
expected=45a835b5dddaf40e84d776549e0b19b3fbd49673b6cc6434ebddbfcd217df776
grep -Fxq "$expected *$iso" "$root/sha256sum.txt"
iso_received=false
for base in "${bases[@]}"; do
  # Start each failed transfer afresh, never append one mirror's partial bytes
  # to another's. At 4 MiB/s this 3 GB fixture needs about twelve minutes.
  if fetch "$base/$iso" "$root/$iso" 900; then
    iso_received=true
    break
  fi
done
[[ "$iso_received" == true ]]
printf '%s  %s\n' "$expected" "$root/$iso" | sha256sum --check
sudo apt-get install -y p7zip-full squashfs-tools
7z e "$root/$iso" -o"$root" casper/filesystem.squashfs
sudo unsquashfs -no-progress -d "$root/filesystem" "$root/filesystem.squashfs"
sudo tar -C "$root/filesystem" -c . | docker import - sde-mint22.3-native
# These are fixed disposable extraction paths in the Actions temporary directory.
sudo rm -rf -- "$root/filesystem"
rm -- "$root/$iso" "$root/filesystem.squashfs"
docker run --rm --entrypoint /bin/cat sde-mint22.3-native /etc/os-release
