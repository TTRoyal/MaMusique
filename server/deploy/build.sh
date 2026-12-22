#!/bin/sh
# Compile l'API dans le conteneur « mamusique » et remplace le binaire en place.
set -e
export PATH=/usr/local/cargo/bin:$PATH CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
cd /workspace/server
cargo build --release --locked
mkdir -p /workspace/bin
cp target/release/mamusique-server /workspace/bin/mamusique-server.new
mv /workspace/bin/mamusique-server.new /workspace/bin/mamusique-server
# Le cache de compilation prend plusieurs centaines de Mo sur un disque partagé.
rm -rf target
