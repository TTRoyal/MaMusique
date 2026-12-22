#!/bin/sh
# Conteneur « mamusique » : lance l'API et la relance si elle s'arrête.
# DATABASE_URL vient des variables d'environnement du conteneur (DevHub).
while true; do
    /workspace/bin/mamusique-server
    echo "API arrêtée (code $?), relance dans 5 s"
    sleep 5
done
