#!/bin/sh
# Conteneur « mamusique-sauvegarde » : une copie de la base par jour dans /sauvegardes, 30 gardées.
# PGHOST, PGUSER, PGPASSWORD et PGDATABASE viennent des variables d'environnement du conteneur.
umask 077
while true; do
    out="/sauvegardes/mamusique-$(date -u +%F).dump"
    if [ ! -e "$out" ]; then
        # Le nom définitif n'est donné qu'à une copie complète et relisible.
        if pg_dump -Fc -f "$out.tmp" && pg_restore --list "$out.tmp" >/dev/null; then
            mv "$out.tmp" "$out"
            echo "$(date -u +%FT%TZ) sauvegarde $out ($(wc -c <"$out") octets)"
            ls -1 /sauvegardes/mamusique-*.dump | sort -r | tail -n +31 | xargs -r rm --
        else
            echo "$(date -u +%FT%TZ) ÉCHEC de la sauvegarde, nouvel essai dans une heure"
        fi
    fi
    sleep 3600
done
