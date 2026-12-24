#!/usr/bin/env bash
# Signe un APK avec la clé actuelle, celle des secrets GitHub :
#   ANDROID_KEYSTORE           fichier .p12 en base64
#   ANDROID_KEYSTORE_PASSWORD  son mot de passe
# Usage : app/sign-release.sh entrée.apk sortie.apk
#
# L'ancienne clé (mamusique.keystore) est publique, donc sans valeur seule. Elle reste ici parce que
# app/signing-lineage.bin prouve avec elle que la nouvelle clé lui succède : une app installée avec
# l'ancienne signature accepte la mise à jour sans être désinstallée, puis refuse l'ancienne clé.
set -euo pipefail
in=$(realpath "$1")
out=$(realpath -m "$2")
cd "$(dirname "$0")"
: "${ANDROID_KEYSTORE:?secret GitHub ANDROID_KEYSTORE manquant}"
: "${ANDROID_KEYSTORE_PASSWORD:?secret GitHub ANDROID_KEYSTORE_PASSWORD manquant}"

APKSIGNER=${APKSIGNER:-$(ls -d "${ANDROID_HOME:-/nonexistent}"/build-tools/*/apksigner 2>/dev/null | sort -V | tail -1 || true)}
key=$(mktemp)
trap 'rm -f "$key"' EXIT
printf %s "$ANDROID_KEYSTORE" | base64 -d > "$key"

# 28 = Android 9, première version qui comprend le changement de clé.
"${APKSIGNER:-apksigner}" sign \
  --lineage "${LINEAGE:-signing-lineage.bin}" --rotation-min-sdk-version 28 \
  --ks mamusique.keystore --ks-key-alias mamusique --ks-pass pass:C6XQIfqNHYqe-G5YwhH5uPt7 \
  --next-signer --ks "$key" --ks-pass env:ANDROID_KEYSTORE_PASSWORD \
  --out "$out" "$in"
"${APKSIGNER:-apksigner}" verify "$out"
