# MaMusique Web

La même app dans un navigateur, installable (PWA). JavaScript sans étape de construction : ce qui est
dans `public/` est servi tel quel par `server.mjs`, un serveur Node sans dépendance.

| Fichier | Rôle |
| --- | --- |
| `server.mjs` | fichiers + relais vers SB'Music (`/sb/api/`, `/sb/token`, `/stream/:id`), le serveur MaMusique (`/v1/`, `/party`, et `/p/` : la page des invités d'une soirée), les photos et les dates de sortie Deezer (`/song-search`, `/song`) et les paroles LRCLIB (`/lyrics`) |
| `deploy.mjs`, `tools/deploy.mjs` | réception et envoi des mises à jour |
| `public/js/api.js`, `normalize.js`, `auth.js` | API SB'Music, mêmes replis que `pc/src/api/` |
| `public/js/reco.js`, `mix.js` | recommandations. **Même algorithme que `pc/src/reco/algo.rs` et `Reco.kt`** : les modifier ensemble |
| `public/js/log.js` | journal d'écoutes et synchro, format de `pc/src/reco/log.rs` |
| `public/js/lyrics.js`, `lyricsview.js` | paroles (LRCLIB) et leur affichage. **Mêmes règles que `pc/src/api/lyrics.rs` et `Lyrics.kt`** : les modifier ensemble |
| `onair.mjs`, `public/js/onair.js`, `onair-pages.js` | radios et podcasts, comme `pc/src/onair.rs` et `OnAir.kt` |
| `public/js/player.js` | file, fondu, suite automatique |
| `public/js/devices.js`, `playback.js` | lecture partagée : une seule musique, le son sur le dernier appareil où on la lance. **Mêmes règles que `pc/src/devices.rs` et `Devices.kt`** |
| `public/js/deck.js` | le lecteur que montre l'interface : `player.js`, ou celui de l'appareil d'où sort le son. L'interface importe `deck.js`, jamais `player.js` |
| `public/js/sleep.js`, `sleep-ui.js` | minuteur de sommeil et sa lune dans le lecteur. **Mêmes règles que `pc/src/player/sleep.rs` et `player/Sleep.kt`** |
| `public/js/party.js`, `party-queue.js` | soirée côté hôte : serveur, invités, file. **Mêmes règles que `pc/src/party.rs`, `player/party_queue.rs` et `PartyHost.kt`** |
| `public/js/party-ui.js`, `party.css`, `qr.js` | page Soirée, bandeau, affichage télé et QR code. Agit sur le lecteur d'ici, ou par commandes `party_*` si la soirée est sur un autre appareil |
| `public/js/playlists.js`, `playlist-editor.js`, `playlists.css` | cover, couleur et transition par playlist. **Mêmes calculs et même format que `pc/src/playlists.rs` et `PlaylistStyles.kt`** |
| `public/js/pages.js`, `shell.js`, `ui.js`, `wave.js`, `app.css` | interface |
| `public/js/desk.js`, `icons-pc.js`, `pc.css` | affichage ordinateur (dès 900 px) : copie de l'app PC |
| `public/sw.js` | ouverture hors ligne, et mises à jour en bloc : une version est gardée et servie en entier, jamais mélangée à la suivante. Tout nouveau fichier (JS ou CSS) doit être ajouté à sa liste |

Le relais existe parce que l'API n'annonce pas d'accès depuis un autre site. Il n'enregistre rien.

Plusieurs onglets ouverts font un seul appareil : celui où on lance la musique la joue, les autres se taisent.

## Affichage ordinateur

Dès 900 px de large, le site reprend l'app PC à l'identique : mesures, couleurs et pictogrammes viennent de `pc/src/ui`. Une retouche d'un côté se fait aussi de l'autre. `wide()` (`ui.js`) choisit l'affichage, `desk.js` écrit les pages, `pc.css` contient tout le style. `icons-pc.js` (Phosphor) est fabriqué par `npm run assets`. En dessous de 900 px, le site suit l'app Android et n'utilise rien de tout cela.

## Radios et podcasts

`onair.mjs` lit les annuaires publics (Radio Browser, Apple) et relaie le son des radios : beaucoup sont
en http, que le navigateur refuse, et lui seul peut lire le titre à l'antenne. Un épisode est lu
directement chez son hébergeur, et par le relais seulement si ça échoue. Le relais (`/stream/onair/`) ne
sert qu'à un compte SB'Music, n'ouvre jamais une adresse interne et n'envoie jamais le jeton.

Logos des radios : l'annuaire n'a souvent qu'une petite icône. `public/radios/logos.txt`, lu aussi par le PC et
Android, donne un grand logo selon le nom ; un logo trop petit reste au centre, ou laisse place à une icône.

Une station ou un épisode circule comme un titre, avec un id `radio:…` ou `podcast:…` et un champ `url`.
Toute fonction qui touche aux titres SB'Music doit les laisser de côté : `isOnAir()` de `onair.js`.
Partagés par le journal : favoris (`station`, `show`) et position dans chaque épisode (`episode`), envoyée à la
pause, au changement, à la fermeture et toutes les 2 min. La plus récente gagne, et un épisode en pause s'y place.
Un épisode lancé pendant qu'un autre appareil le joue continue où il en est là-bas (`live`).

## Mode DJ

`dj.js` est la troisième copie du moteur (`pc/src/player/beats.rs` et `dj.rs`, `DjAnalysis.kt` et
`DjMix.kt`), à garder identique. `dj-worker.js` calcule, `dj-mix.js` joue, `decks.js` dessine les platines.

## Connexion

Dans l'application du tableau de bord dev.sb-music.com, ajouter l'adresse de retour
`https://mamusique-web.dev.tweastly.com/callback`. Le `client_id` vient de la variable `SB_CLIENT_ID`,
sinon l'app le demande à la première connexion.

## Développement

```sh
npm start        # http://localhost:3000 ; SB_BASE, MA_BASE, DEEZER_BASE et LRCLIB_BASE changent les serveurs appelés
                 # RADIO_BASE et APPLE_BASE aussi, avec ONAIR_ALLOW_LOCAL=1 pour un faux serveur local
npm test
npm i && npm run assets   # seulement pour changer la police ou les icônes
```

## DevHub

Projet `mamusique-web` (Node 22, port 3000, public), lancé par `/workspace/start.sh`, qui relance le serveur
dès qu'il s'arrête. **Ne rien copier à la main** : `release.yml` met le site à jour après chaque sortie,
avec le même numéro que l'APK et l'exe. Un push sur `dev` met à jour la Bêta, un push sur `main` la Prod.
Les pages ouvertes prennent la nouvelle version au lancement suivant.

GitHub signe un jeton que `deploy.mjs` vérifie (ce dépôt, ce workflow, la branche `dev` ou `main`) : il n'y
a aucun secret à garder. Un nouveau `server.mjs` est d'abord démarré à côté, et refusé s'il ne répond pas.
Pour revenir en arrière, annuler le commit sur la branche. L'envoi précédent reste dans `public.old`
et `prod.old`.

### Kit Discord

L'app Android a besoin du kit fermé de Discord, qui ne doit pas être publié. Il se dépose une fois sur
`/p/discord-kit` (`kit.mjs` n'accepte que ce fichier, d'après son empreinte), reste dans `/workspace/kit`,
et `release.yml` le reprend avec son jeton GitHub (`tools/kit.mjs`). Nouvelle version du kit : changer la
taille et l'empreinte dans `kit.mjs`, effacer l'ancien fichier, puis déposer le nouveau.

### Prod et Bêta

Le choix est dans les réglages de l'app (cookie `mm_channel`), à la même adresse. Bêta est
`/workspace/web/public`, Prod est `/workspace/prod`. `server.mjs` est commun aux deux et suit `dev` : il
doit rester compatible avec la version Prod, comme les données gardées dans le navigateur.

## Claude (serveur MCP)

`https://mamusique-web.dev.tweastly.com/mcp` relie Claude au compte SB'Music de la personne : chercher, lancer et piloter la musique sur ses appareils, gérer playlists, likes et réglages. À ajouter dans Claude, sur ordinateur : Connecteurs, puis connecteur personnalisé.

| Fichier | Rôle |
| --- | --- |
| `mcp.mjs` | Protocole (HTTP simple, sans session) et pochettes signées pour les cartes |
| `claude-auth.mjs` | OAuth 2.1 (PKCE) : page « Autoriser », puis autorisation de SB'Music. Seules les adresses de retour de Claude sont acceptées |
| `claude-store.mjs` | Accès donnés, chiffrés dans `CLAUDE_DIR` (`../claude` par défaut), jamais servis |
| `claude-tools.mjs` | Les outils et leurs descriptions |
| `claude-party.mjs` | Les soirées : ouvertes par Claude, reprises par l'appareil comme celle d'un autre appareil (`party_take`) |
| `claude-api.mjs` | SB'Music et serveur MaMusique au nom du compte |
| `claude-card.mjs` | La carte affichée dans la conversation à chaque action (MCP Apps). Changer son adresse (`CARD`) quand elle change |

Musique lancée sans appareil nommé : elle part sur celui d'où la personne écrit. Claude ne le sait pas, la carte si : elle réclame la lecture avec un ticket à usage unique. Sans carte (Claude Code), c'est le dernier appareil utilisé. L'app doit être ouverte sur l'appareil.

Test de bout en bout, avec de faux serveurs : `node --test test/claude.test.mjs`.
