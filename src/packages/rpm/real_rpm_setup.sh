#!/usr/bin/env bash
# Builds three test packages in a Fedora container, signs two with throwaway keys (RSA and EdDSA), installs them with the real rpm, and
# leaves the fingerprints of the signers in /fp-rsa and /fp-eddsa. The container is thrown away by the test; nothing of the host is touched.
export LC_ALL=C
set -e
dnf -y -q install rpm-build rpm-sign gnupg2 >/dev/null
export GNUPGHOME=/root/gnupg; mkdir -m700 "$GNUPGHOME"
gpg --batch --pinentry-mode loopback --passphrase '' --quick-gen-key 'Rsa Signer' rsa3072 sign never 2>/dev/null
gpg --batch --pinentry-mode loopback --passphrase '' --quick-gen-key 'Eddsa Signer' ed25519 sign never 2>/dev/null
fp() { gpg --list-keys --with-colons "$1" | awk -F: '/^fpr/ {print $10; exit}'; }
fp 'Rsa Signer' > /fp-rsa; fp 'Eddsa Signer' > /fp-eddsa
gpg --export -a > /root/keys.asc; rpm --import /root/keys.asc
spec() { printf 'Name: %s\nVersion: 1.0\nRelease: 1\nSummary: probe\nLicense: MIT\nBuildArch: noarch\n%%description\nprobe\n%%files\n' "$1" > "/root/$1.spec"; rpmbuild -bb "/root/$1.spec" >/dev/null 2>&1; }
for name in fsrsa fseddsa fsunsigned; do spec "$name"; done
out=/root/rpmbuild/RPMS/noarch
echo '%_gpg_name Rsa Signer' > /root/.rpmmacros;   rpmsign --addsign "$out/fsrsa-1.0-1.noarch.rpm" >/dev/null 2>&1
echo '%_gpg_name Eddsa Signer' > /root/.rpmmacros; rpmsign --addsign "$out/fseddsa-1.0-1.noarch.rpm" >/dev/null 2>&1
rpm -K "$out/fsrsa-1.0-1.noarch.rpm" "$out/fseddsa-1.0-1.noarch.rpm" | grep -c 'signatures OK' | grep -qx 2
rpm -i "$out/fsrsa-1.0-1.noarch.rpm" "$out/fseddsa-1.0-1.noarch.rpm"
rpm -i --nosignature "$out/fsunsigned-1.0-1.noarch.rpm"
