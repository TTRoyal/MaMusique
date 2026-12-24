#!/usr/bin/env bash
# Vérifie en une seconde que les secrets de signature sont présents et bien collés, avant de payer
# les compilations. Voir sign-release.sh.
set -uo pipefail
EXPECTED=44c82b175dc52ac20af9b30407ebf2389996e7999af2fed19d0b47f361778c7e
fail() { echo "::error::$1"; exit 1; }
[ -n "${ANDROID_KEYSTORE:-}" ] || fail "Secret GitHub ANDROID_KEYSTORE manquant"
[ -n "${ANDROID_KEYSTORE_PASSWORD:-}" ] || fail "Secret GitHub ANDROID_KEYSTORE_PASSWORD manquant"
key=$(mktemp); trap 'rm -f "$key"' EXIT
printf %s "$ANDROID_KEYSTORE" | base64 -d > "$key" 2>/dev/null || fail "ANDROID_KEYSTORE est mal collé (base64 illisible)"
cert=$(openssl pkcs12 -in "$key" -passin env:ANDROID_KEYSTORE_PASSWORD -nokeys -clcerts 2>/dev/null) \
  || fail "La clé ne s'ouvre pas : ANDROID_KEYSTORE incomplet ou ANDROID_KEYSTORE_PASSWORD faux"
got=$(openssl x509 -noout -fingerprint -sha256 <<< "$cert" | sed 's/.*=//; s/://g' | tr A-F a-f)
[ "$got" = "$EXPECTED" ] || fail "ANDROID_KEYSTORE n'est pas la bonne clé"
echo "Clé de signature OK"
