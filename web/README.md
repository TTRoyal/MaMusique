# MaMusique Web

La même app dans un navigateur, installable (PWA). JavaScript sans étape de construction : ce qui est
dans `public/` est servi tel quel par `server.mjs`, un serveur Node sans dépendance.

| Fichier | Rôle |
| --- | --- |
| `server.mjs` | fichiers + relais vers SB'Music (`/sb/api/`, `/sb/token`, `/stream/:id`), le serveur MaMusique (`/v1/`) et les photos Deezer |
| `public/js/api.js`, `normalize.js`, `auth.js` | API SB'Music, mêmes replis que `pc/src/api/` |
| `public/js/reco.js`, `mix.js` | recommandations. **Même algorithme que `pc/src/reco/algo.rs` et `Reco.kt`** : les modifier ensemble |
| `public/js/log.js` | journal d'écoutes et synchro, format de `pc/src/reco/log.rs` |
| `public/js/player.js` | file, fondu, suite automatique, écran verrouillé |
| `public/js/devices.js`, `playback.js` | lecture partagée : publie le lecteur d'ici, suit et commande les autres. **Mêmes règles que `pc/src/devices.rs` et `Devices.kt`** |
| `public/js/deck.js` | le lecteur que montre l'interface : `player.js`, ou celui de l'appareil choisi. L'interface importe `deck.js`, jamais `player.js` |
| `public/js/devices-ui.js` | bouton et liste « Appareils » |
| `public/js/pages.js`, `shell.js`, `ui.js`, `wave.js`, `app.css` | interface |
| `public/sw.js` | ouverture hors ligne ; tout nouveau fichier JS doit être ajouté à sa liste |

Le relais existe parce que l'API n'annonce pas d'accès depuis un autre site. Il n'enregistre rien.

Plusieurs onglets ouverts font un seul appareil : celui où on lance la musique la joue, les autres se taisent.

Pas encore ici : soirée, transitions DJ (un fondu à la place) et
éditeur de playlist (les réglages faits dans les autres apps sont affichés).

## Connexion

Dans l'application du tableau de bord dev.sb-music.com, ajouter l'adresse de retour
`https://mamusique-web.dev.tweastly.com/callback`. Le `client_id` vient de la variable `SB_CLIENT_ID`,
sinon l'app le demande à la première connexion.

## Développement

```sh
npm start        # http://localhost:3000 ; SB_BASE, MA_BASE et DEEZER_BASE changent les serveurs appelés
npm test
npm i && npm run assets   # seulement pour changer la police ou les icônes
```

## DevHub

Projet `mamusique-web` (Node 22, port 3000, public), lancé par `/workspace/start.sh`. Le conteneur n'a pas
d'accès à GitHub après sa création : recopier les fichiers modifiés de `web/` dans `/workspace/web`,
comparer les sha256, puis redémarrer le projet. Les pages ouvertes prennent la nouvelle version au
lancement suivant.

### Prod et Bêta

Le choix est dans les réglages de l'app (cookie `mm_channel`), à la même adresse. Bêta est
`/workspace/web/public`. Prod est `/workspace/prod` : une copie de `web/public` prise sur `main`, à
remplacer puis redémarrer à chaque mise en prod. Sans ce dossier, seule la Bêta est servie. `server.mjs`
est commun aux deux : il doit rester compatible avec la version Prod, comme les données gardées dans
le navigateur.
