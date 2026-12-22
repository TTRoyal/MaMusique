# Serveur MaMusique

API Rust (axum + PostgreSQL) qui partage entre l'app PC et l'app Android le journal des écoutes et
des « Je n'aime pas ». Les recommandations et la lecture restent dans les apps : **si le serveur
est injoignable, l'app garde ses événements et les renvoie plus tard**, sans rien bloquer.

Adresse : `https://mamusique.dev.tweastly.com`. Toutes les réponses sont en JSON ; une erreur a la
forme `{"error": "…"}`.

## Connexion : `POST /v1/session`

```json
{ "sb_access_token": "…", "device": { "id": "<deviceId>", "name": "PC de Mathéo", "kind": "pc" } }
```

→ `{ "token": "…" }`, à garder dans le stockage chiffré de l'app, puis à envoyer dans
`Authorization: Bearer <token>`.

- Le serveur demande à SB'Music (`GET /me`) à qui est le jeton, puis l'oublie.
- `kind` : `pc` ou `android`. `id` : le `deviceId` du journal.
- Le jeton n'expire pas. Se reconnecter avec le même `id` remplace l'ancien.
- `401` : jeton SB'Music refusé (le rafraîchir). `403` : serveur réservé à un autre compte (ne pas
  réessayer). `429` ou `502` : réessayer plus tard.

`DELETE /v1/session` déconnecte l'appareil (`204`). Ses événements sont conservés.

## Synchro : `POST /v1/sync`

```json
{ "cursor": 0, "events": [ { "uid": "<uuid>", "type": "listen", "at": 1797948000000, "…": "…" } ] }
```

→
```json
{ "cursor": 42, "more": false, "events": [ … ], "rejected": [ { "index": 3, "reason": "…" } ] }
```

- `events` (envoi) : 500 au plus, 8 Ko chacun. Seul `uid` est lu ; le reste est rendu tel quel, donc
  de nouveaux champs ou types ne demandent aucun changement ici.
- Renvoyer un `uid` déjà reçu est sans effet. **En cas de coupure, renvoyer le même lot.**
- `cursor` : `0` la première fois, puis la dernière valeur reçue. Ne l'enregistrer qu'après avoir
  écrit les événements reçus dans le journal local.
- `events` (réponse) : ce qui est arrivé depuis le curseur, 1000 au plus, dans l'ordre d'arrivée (pas
  selon `at`). L'app y retrouve aussi ses propres envois : ignorer les `uid` déjà connus.
- `more: true` : rappeler tout de suite avec le nouveau curseur.
- `rejected` : événements invalides de l'envoi, à ne plus renvoyer.
- `401` : appareil déconnecté, refaire `POST /v1/session`.

`GET /health` répond `ok` si la base répond.

## Développement

```sh
TEST_DATABASE_URL=postgres://postgres@127.0.0.1:5432/postgres cargo test
```

Les tests créent une base neuve à chaque fois : utiliser un PostgreSQL local, jamais celui de DevHub.

## DevHub

Le projet `mamusique` a trois conteneurs :

| Conteneur | Rôle | Fichiers |
| --- | --- | --- |
| `mamusique` | l'API, port 8080 | sources dans `/workspace/server`, lancée par `/workspace/start.sh` |
| `mamusique-db` | PostgreSQL 17, sans port public | base `mamusique` |
| `mamusique-sauvegarde` | une copie par jour, 30 gardées | `/sauvegardes`, `/workspace/start.sh` = `deploy/backup.sh` |

Les mots de passe sont dans les variables d'environnement DevHub, jamais dans le repo : `DATABASE_URL`
pour l'API, `PGHOST`, `PGUSER`, `PGPASSWORD` et `PGDATABASE` pour la sauvegarde. `MAX_USERS` (1 par
défaut) est le nombre de comptes acceptés : le premier compte connecté prend la place.

**Mettre à jour l'API** : copier `server/` dans `/workspace/server`, monter la mémoire du conteneur
à 1,5 Go le temps de compiler, lancer `deploy/build.sh`, remettre 256 Mo, redémarrer.

**Restaurer** une copie, API arrêtée, depuis `mamusique-sauvegarde` :

```sh
pg_restore --clean --if-exists --no-owner -d mamusique /sauvegardes/mamusique-AAAA-MM-JJ.dump
```
