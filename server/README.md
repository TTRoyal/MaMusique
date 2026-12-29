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
- `kind` : `pc`, `android` ou `web`. `id` : le `deviceId` du journal.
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

## Mode party

L'hôte ouvre une soirée depuis une app et affiche un QR code ; ses invités pilotent sa musique depuis
une page web, sans compte. Le serveur ne fait que relayer, en mémoire (`src/party.rs`) : un redémarrage
termine les soirées en cours. La recherche est faite par l'app de l'hôte.

| Qui | Route | Rôle |
| --- | --- | --- |
| Appareil connecté | `POST /party` | → `{code, token, path}` ; `path` est la page à mettre dans le QR code. `409` si un autre appareil du compte en a déjà une |
| Hôte (`Bearer <token>` de la soirée) | `POST /party/{code}/state` | publie l'état du lecteur, à chaque changement et toutes les 20 s |
| | `GET /party/{code}/commands?after=N` | attend jusqu'à 25 s les commandes après le n° `N` → `{commands, guests, people, people_rev}` ; avec `&people=<people_rev>`, répond aussi dès que la liste des invités change |
| | `POST /party/{code}/reply` | `{seq, result}` ; `result.error` est montré à l'invité |
| | `POST /party/{code}/guest` | `{guest, control?, blocked?}` : droits d'un invité, le retirer (`blocked`) ou le reprendre |
| | `DELETE /party/{code}` | termine la soirée |
| Invité | `GET /p/{code}` | la page. Le lien et le QR code passent par le site (`https://mamusique-web.dev.tweastly.com/p/{code}`), qui la relaie ; l'adresse directe marche aussi |
| | `GET /party/{code}` | avant d'entrer : `{host, track}` |
| | `GET /party/{code}/state?guest=…&name=…&rev=N` | attend jusqu'à 25 s un état plus récent que `N` |
| | `POST /party/{code}/cmd` | `{guest, name, action, q, id}` → la réponse de l'hôte |

- État : `{host, playing, position, control, track, queue}`, avec `{id, title, artist, duration, cover, by}`
  pour chaque titre, en secondes. `control: false` réserve la lecture à l'hôte ; `join_control: false` la
  refuse seulement aux nouveaux invités, que l'hôte règle ensuite un par un. Un titre envoyé avec `guest`
  (l'identifiant de l'invité) arrive chez chacun avec `mine` à la place.
- `people` : `{id, name, control, blocked}` par invité. Un invité retiré reçoit `403` avec `removed: true`.
  L'identifiant vient de son navigateur : en effaçant ses données, il peut revenir.
- `action` : `play`, `pause`, `next`, `previous`, `search` (avec `q`, → `{tracks}`) ou `add` (avec `id`).
- Une soirée appartient au compte : l'appareil qui joue la décrit dans son lecteur partagé (`party`), les
  autres l'affichent, la gèrent et peuvent la reprendre avec le même `token`. Voir « Lecture partagée ».
- `410` : soirée terminée, par l'hôte, après 10 min sans lui ou après 12 h.

### Types d'événements

Le plus grand `at` gagne pour une même cible ; `on: false` annule. Le détail est en tête de
`pc/src/reco/log.rs`.

| `type` | Cible | Sens |
| --- | --- | --- |
| `listen` | | une écoute |
| `dislike` | `track.id` | « Je n'aime pas » |
| `like` | `track.id` | titre liké, ou plus (`on: false`) : garde la date ; le compte SB'Music fait foi |
| `hide` | `playlist.id` | playlist masquée, faute de pouvoir la supprimer sur SB'Music |
| `follow` | `artist.name` | artiste suivi par son nom, faute d'identifiant SB'Music |
| `playlist` | `playlist.id` | tous les réglages d'une playlist, dans `settings` |
| `station` | `station.id` | radio gardée |
| `setting` | `setting.id` | réglage commun, dans `value` : `transition`, `transition_secs`, `party_control`, `show_audio_quality`, `show_quota`, `discord_status`, `party_tv_qr` |
| `show` | `show.id` | podcast suivi |
| `episode` | `track.id` | où tu en es dans un épisode de podcast : `position` et `duration` en secondes, sans `on` |

### Une écoute

Un événement `listen` est noté à la fin du titre. Depuis le 30/12/2026, il dit aussi dans quelles circonstances il
a été écouté. Rien ne s'en sert encore : ces champs sont gardés pour plus tard, et absents des écoutes d'avant.

| Champ | Sens |
| --- | --- |
| `at` | heure de fin (ms depuis 1970) |
| `start` | heure où le son est parti ; `at` - `start` - `played` donne le temps en pause, à une seconde près |
| `tz` | décalage avec l'heure universelle, en minutes (60 : heure d'hiver à Paris) |
| `played`, `duration` | temps écouté et durée du titre (s) |
| `from`, `to` | où en était le titre au début et à la fin (s) : `to` dit à quel moment il a été passé |
| `end` | `done`, `skip` (« suivant ») ou `stop` (autre chose lancé, app fermée) |
| `source` | nom de la liste lancée (« ton mix du jour », un album, une recherche…) |
| `playlist.id` | playlist d'où vient le titre |
| `auto` | `true` : ajouté par la suite automatique, pas choisi |
| `shuffle`, `repeat` | `true` en aléatoire ; `one` ou `all` en répétition |
| `volume` | de 0 à 1 (sur Android, celui du téléphone) |
| `output` | Android : `bluetooth`, `wired`, `speaker` ou `other` |
| `car` | `true` : relié à Android Auto |
| `device`, `deviceId`, `app` | appareil, et numéro de version de l'app (absent sur le site) |

`source`, `volume`, `output`, `shuffle` et `repeat` sont ceux du début de l'écoute. Un `onair` (radio, podcast) porte
`tz` et `app`.

## Mix du jour : `/v1/mix/{day}`

Le premier appareil qui calcule le mix le fixe pour tous. `day` est le nombre de jours depuis le
1er janvier 1970, à la date locale de l'appareil.

- `GET` : le mix tel qu'il a été envoyé, ou `404` s'il n'existe pas encore.
- `PUT` avec le mix (objet JSON, 64 Ko au plus) : rend le mix gardé, celui de l'autre appareil s'il est
  arrivé avant. `400` si `day` est à plus d'un jour de la date du serveur. Gardé 30 jours.

## Playlists de la semaine : `/v1/week/{day}`

Même fonctionnement que le mix du jour, une fois par semaine : `day` est le lundi où elle commence. Le corps
est `{ "week": …, "playlists": [{ "id", "name", "about", "image", "tracks" }] }`, 128 Ko au plus.

## Bilan d'écoute : `/v1/bilan`

Le mois ou l'année du compte, calculé d'après tout le journal (`src/bilan.rs`). Les phrases viennent aussi
d'ici : les apps ne font que mettre en page, donc le PC, le téléphone et le site montrent la même chose.

- `GET /v1/bilan?period=2026-12&tz=Europe/Paris` (ou `period=2026`, et `name=` pour le prénom du récap) :
  `title`, `text`, `stats`, `print`, `artists`, `titles`, `moments`, `bars`, `style`, `soundtrack`, `note`,
  `previous` et `next` (périodes voisines ou `null`). L’année ajoute `prints` (une case par mois), `recap` et `slides`
  (les écrans du récap). Le temps en voiture vient des écoutes marquées `"car": true` (téléphone relié à Android
  Auto) ; sans elles, il n'est pas montré. Sous 30 minutes d'écoute, `enough` vaut `false` et seuls `title` et `text` restent.
- `GET /v1/bilan/home` : l'annonce de l'accueil, ou `null` (récap du 1er décembre au 15 janvier, bilan du mois
  passé pendant sept jours).
- `GET /v1/bilan/card?period=…&format=story|square&name=…` : la carte à partager, en PNG.
- `GET /v1/styles` : `{ "styles": ["Techno", …] }`, les styles de tout le journal du plus au moins écouté. Les apps
  rangent ainsi les tuiles de la page de recherche. `all` : tous les styles, même précis (« Hard techno »), les plus
  écoutés d'abord, pour choisir ceux qu'on coupe.
- `POST /v1/released` avec `{ "ask": ["id", …], "found": { "id": "2014-02-03" } }` (1500 au plus chacun) :
  garde les dates de sortie trouvées par l'app et rend celles déjà connues, `{ "dates": { "id": "2014-02-03" } }`.
  La première date reçue reste : un titre connu n'est plus jamais cherché.
- `POST /v1/styles` avec `{ "tracks": [{ "id": "…", "title": "…", "artist": "…" }] }` (1500 au plus) :
  `{ "tracks": { "<id>": ["Hard techno", "Techno"] } }`, pour sauter les titres d'un style coupé. Liste vide : style
  introuvable. Titre absent : pas encore cherché, à redemander un peu plus tard. Attente : cinq secondes au plus.

Règles : une minute compte une seule fois (deux appareils en même temps : le titre lancé en dernier) ;
artistes et styles classés au temps écouté, titres au nombre d'écoutes (à égalité : le plus écouté en entier) ; une écoute vaut 30 s ou la moitié du titre, une boucle compte ses tours ;
chaque artiste d'un titre a son temps. Rien ne dit sur quel appareil la musique a été écoutée. Une empreinte (`print`) est une liste de couches à dessiner dans l'ordre,
24 valeurs de 0 à 1 chacune.

Style musical (`src/styles.rs`) : SB'Music n'en donne pas. Dès qu'un titre nouveau arrive dans le journal, le
serveur cherche en fond ses étiquettes sur MusicBrainz (le titre, puis l'artiste) et son genre sur Apple Music, et
garde la réponse dans la table `styles`. Seuls le titre et l'artiste sont envoyés. Du plus précis au plus large :
étiquettes du titre (deux voix au moins), genre d'Apple, étiquettes de l'artiste, puis « Dance », « Pop »… `style`
vaut `null` tant que moins de 60 % du temps d'écoute a un style connu.

## Goûts par style et par moment : `/v1/tastes`

`POST` avec `{ "artists": ["daft punk", …], "when": "now|today|any", "car": false, "tz": "Europe/Paris" }` (noms en
minuscules, 1 500 au plus) rend `{ "artists": { "daft punk": [style, moment] } }`, deux notes de -1 à 1 calculées
sur tout le journal (`src/taste.rs`). `style` : écoutes-tu souvent ce style ? `moment` : l'écoutes-tu plutôt à cette
heure-ci, en semaine ou le week-end, en voiture ? Peu d'écoutes : la note reste près de 0. Un artiste au style
inconnu est absent. Les apps ajoutent ces notes aux leurs pour le mix du jour (`today`), les playlists de la semaine
(`any`) et la suite automatique (`now`).

Les styles d'artistes jamais vus sont demandés à MusicBrainz, dix noms par question. La réponse n'attend pas plus de
cinq secondes ; le reste arrive en fond et sert la fois suivante. Seuls des noms d'artistes sont envoyés.

Écoute en voiture : un événement `listen` porte `"car": true` quand le téléphone était relié à Android Auto.

## Cover d'une playlist : `/v1/playlists/{id}/cover`

Une image JPEG par playlist, réduite par l'app (100 Ko au plus).

- `PUT` avec l'image en corps : remplace l'ancienne, `204`.
- `GET` : l'image, ou `404`.
- `DELETE` : `204`, même s'il n'y en avait pas.

## Lecture partagée : `/v1/player`

Une seule musique pour tous les appareils d'un compte : même titre, même file, même endroit. Le son sort d'un
seul, le dernier où la lecture a été lancée. Tout est en mémoire, et ces règles sont dans les apps :

- La musique est tenue par l'appareil qui joue, sinon par celui dont `used` est le plus grand, même éteint. Les
  autres montrent son lecteur. Une soirée en ligne passe avant tout.
- Lancer un titre ou appuyer sur lecture amène le son sur l'appareil où on le fait, avec la file et la position.
  Changer de titre aussi, si la musique est en pause. Le reste (pause, suivant pendant la lecture, déplacement,
  file, aléatoire, répétition) est une commande à distance. Ce choix tient dans une fonction par app :
  `comes_here` (`pc/src/deck.rs`), `comesHere` (`Devices.kt` et `playback.js`).
- L'appareil où la lecture démarre prend un `used` plus grand que tous les autres et leur envoie `pause`. Si deux
  jouent quand même, celui au plus petit `used` s'arrête. Ouvrir une app ne change rien.

**Publier** son lecteur, `POST /v1/player` (`204`), à chaque changement (titre, lecture ou pause, saut,
volume, file) et après chaque reconnexion, mais pas à intervalle régulier :

```json
{ "playing": true, "position": 83.5, "volume": 0.8, "shuffle": false, "repeat": "off", "source": "ton mix du jour",
  "sleep": { "left": 1200 }, "used": 1797948000000, "multi": true,
  "track": { "id": "…", "title": "…", "artist": "…", "duration": 215.0, "thumbnail": "https://…" },
  "queue": [ { "id": "…", "title": "…", "artist": "…" } ], "index": 3 }
```

Le serveur ne lit que `playing` et `multi`. Sans `multi: true` (apps d'avant le 23/12/2026), un seul appareil
joue : quand l'un démarre, le serveur envoie `pause` aux autres qui ne l'ont pas non plus. `track` a la forme du journal, les temps sont en secondes, `queue` a
200 titres au plus autour de `index`, le tout fait 64 Ko au plus. `used` (ms depuis 1970) : dernière fois que
la lecture y a été lancée (les apps d'avant le 24/12/2026 le changent à chaque usage). `sleep` : minuteur de sommeil,
`{ "left": secondes }` ou `{ "end": true }` (fin du titre), absent ou `null` sans minuteur ; il suit la musique d'un appareil à
l'autre, et c'est celui qui joue qui l'applique. `gone: true` :
l'app se ferme, à traiter comme hors ligne. `journal` : dernière position du journal où cet appareil a envoyé des
événements ; un appareil dont le curseur est plus petit appelle `/v1/sync` tout de suite, sans attendre 5 min.

**Écouter** en continu, `GET /v1/player?rev=N` : répond dès qu'il y a du nouveau, sinon après 25 s
(délai client : 35 s). Rappeler aussitôt avec le `rev` reçu, `0` la première fois.

```json
{ "rev": 1797948000042,
  "devices": [ { "id": "…", "name": "PC de Mathéo", "kind": "pc", "online": true, "age_ms": 1200, "state": { } } ],
  "commands": [ { "seq": 1797948000041, "cmd": { "action": "pause", "from": "<deviceId>" } } ] }
```

- `devices` : les autres appareils. `state` vaut `null` avant leur première publication. Position
  actuelle = `position` + `age_ms` / 1000 si `playing` et `online`. Un appareil hors ligne reste 24 h.
- `commands` : à exécuter dans l'ordre, en ignorant un `seq` déjà vu, puis republier son lecteur. Une
  commande non reçue en 15 s est abandonnée.

**Piloter**, `POST /v1/player/cmd` avec `{ "to": "<id>", "cmd": { "action": "…" } }` (`204`, ou `404`
si l'appareil est hors ligne) :

- `play`, `pause`, `next`, `previous` ; `seek` avec `position` ; `volume` avec `value` (0 à 1) ;
  `shuffle` et `repeat` avec `value` ; `sleep` avec `value` (même forme que `sleep` plus haut, `null` pour l'enlever).
- `pause` peut porter `before` : à ignorer si le `used` de l'appareil n'est pas plus petit (relancé entre-temps).
- `take` avec `state` : jouer cet état (titre lancé depuis un autre appareil).
- `queue` avec `state` : remplacer la file sans couper le titre en cours.
- Soirée : `state.party` = `{code, token, path, hop, host, since, control, guests, people, by, filling, offline,
  error}`, avec `by` = `{idTitre: [invité, prénom]}` et `since` en ms depuis 1970. Commandes, avec `code` :
  `party_play` (`tracks`, `index` : ce titre tout de suite, la suite après les titres choisis), `party_next` et `party_add` (`tracks`), `party_jump` et
  `party_remove` (`id`), `party_move` (`id`, `before` = id du titre suivant, absent : à la fin), `party_guest`
  (`guest`, `control`, `blocked`), `party_control` (`value`), `party_fill`, `party_end`.
- Reprendre une soirée : charger `state`, publier avec le même `code` et `hop` + 1. L'appareil qui voit un
  `hop` plus grand que le sien la lâche sans la terminer. `party_take` demande à l'autre de le faire.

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
à 1,5 Go le temps de compiler, lancer `deploy/build.sh` en arrière-plan (environ 2 min), remettre
256 Mo, redémarrer.

**Restaurer** une copie, API arrêtée, depuis `mamusique-sauvegarde` :

```sh
pg_restore --clean --if-exists --no-owner -d mamusique /sauvegardes/mamusique-AAAA-MM-JJ.dump
```
