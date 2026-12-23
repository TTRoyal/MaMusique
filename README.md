# MaMusique

App Android native (Kotlin + Jetpack Compose) qui utilise l'[API SB'Music](https://dev.sb-music.com/docs).
App perso, non publiée sur le Play Store.

## Fonctionnalités

- Connexion à ton compte SB'Music (OAuth 2.0 + PKCE, aucun serveur nécessaire)
- Accueil : nouveautés et écoutés récemment
- Recherche de titres, artistes et albums
- Pages album, artiste et playlist (lecture et lecture aléatoire)
- Bibliothèque : tes playlists et tes titres likés
- Lecteur : lecture / pause, suivant / précédent, barre de progression, like, mini-lecteur
- Lecture en arrière-plan avec notification, contrôles sur l'écran verrouillé, casque Bluetooth,
  pause automatique quand tu débranches le casque

## Ouvrir dans Android Studio

1. **Crée l'app côté SB'Music** sur <https://dev.sb-music.com/dashboard>, récupère son `client_id`
   et ajoute la Redirect URI **`com.mamusique.app://callback`**.
2. **File > Open** et choisis le dossier racine du repo. Attends la fin de la synchro Gradle.
3. Ouvre le fichier `local.properties` (créé par Android Studio à la racine) et ajoute :
   ```properties
   sb.clientId=ton_client_id
   ```
   Ce fichier n'est jamais commité.
4. Branche ton téléphone en USB (débogage USB activé) ou lance un émulateur, puis ▶ **Run 'app'**.

## Mises à jour automatiques

À chaque push sur le repo, le workflow GitHub Actions **Build APK** compile l'app et publie
une **release** GitHub (`build-<numéro>`) avec l'APK. Au démarrage (et à chaque retour dans
l'app), MaMusique regarde la dernière release et propose de l'installer si elle est plus récente.

Le repo est privé, donc l'app a besoin d'un **token GitHub en lecture seule** :

1. Sur <https://github.com/settings/personal-access-tokens/new> : crée un *fine-grained token*,
   *Repository access* : **Only select repositories → MaMusique**,
   *Permissions → Repository permissions → Contents* : **Read-only**. Mets une longue expiration.
2. Ajoute-le dans `local.properties` : `gh.token=github_pat_...`
3. Lance l'app une fois depuis Android Studio : le token est mémorisé (chiffré) dans l'app, les
   versions installées ensuite depuis GitHub le gardent.

La première fois, Android demande d'autoriser MaMusique à installer des applications.

Toutes les versions sont signées avec la même clé (`app/mamusique.keystore`, commitée exprès
car le repo est privé), que ce soit depuis Android Studio ou GitHub Actions : c'est ce qui permet
d'installer une mise à jour par-dessus l'app existante.

L'APK de chaque build est aussi téléchargeable dans l'onglet *Releases* du repo.
Pour que les APK compilés par GitHub contiennent ton `client_id`, ajoute-le comme secret du repo :
*Settings > Secrets and variables > Actions > New repository secret*, nom `SB_CLIENT_ID`.

## Pas de serveur ?

Non. L'API utilise OAuth « Authorization Code + PKCE » : l'app est un client *public*,
elle n'a pas de `client_secret` à cacher. La connexion s'ouvre dans un onglet Chrome
(Custom Tab), puis SB'Music renvoie vers `com.mamusique.app://callback`. Les tokens sont chiffrés
avec une clé de l'Android Keystore et rafraîchis automatiquement.

## ⚠️ Points à vérifier

- **Formats de réponse** : la doc ne décrit que la réponse de `/search`. Le fichier
  `api/Normalize.kt` accepte plusieurs formes courantes ; si un écran reste vide, c'est
  là qu'il faut ajuster.
- **Limite de débit** : 40 requêtes / 30 s. La recherche attend 400 ms après la dernière
  frappe, et l'app réessaie une fois après un `429` (en respectant `Retry-After`).
- **Audio** : `/streams/:id` renvoie de l'Ogg/Opus, lu nativement par ExoPlayer.

## Trois apps, une seule version

**Chaque modification se fait sur Android (`app/`), PC (`pc/`) et web (`web/`)**, et chaque sortie contient les trois.
Un push sur `dev` sort la Bêta N, un push sur `main` la Prod N : `release.yml` publie l'APK et l'exe, puis met
le site https://mamusique-web.dev.tweastly.com au même numéro. Titre des commits : `Android :`, `PC :` ou
`Web :` si une seule app est touchée. Voir `web/README.md` pour la version web.

## Structure

```
app/src/main/java/com/ttroyal/mamusique/
├── Config.kt               URLs SB'Music, scopes, client_id
├── MaMusiqueApp.kt         objets partagés (HTTP, tokens, API, images)
├── MainActivity.kt         navigation, onglets, retour OAuth
├── auth/                   OAuth PKCE, stockage chiffré et refresh des tokens
├── api/                    appels à l'API et normalisation des réponses
├── player/                 PlaybackService (ExoPlayer + MediaSession) et connexion côté UI
└── ui/                     thème, composants et écrans Compose
```

Stack : Kotlin, Jetpack Compose (Material 3), Navigation Compose, Media3 ExoPlayer,
OkHttp, kotlinx.serialization, Coil.

## App PC (Windows)

Le dossier `desktop/` contient l'app PC (Kotlin + Compose Desktop), avec la même DA et la même API.

- **Installer** : télécharge `MaMusique-PC-N.msi` dans la dernière release `pc-build-N` du repo, puis lance-le
  (Windows peut afficher « Windows a protégé votre ordinateur » : *Informations complémentaires* → *Exécuter quand même*).
- **Mises à jour automatiques** : chaque push qui touche `desktop/` publie une release `pc-build-N` (workflow « Build PC »).
  L'app vérifie toutes les 2 h, télécharge l'installeur en arrière-plan et l'installe à la fermeture
  (ou tout de suite via « Mise à jour prête » en bas de la bibliothèque).
  Le repo étant privé, il faut un token GitHub en lecture seule : secret `UPDATE_TOKEN` du repo (intégré aux installeurs),
  ou à coller une fois dans *Réglages et mises à jour* (menu de l'avatar).
- **Connexion** : même adresse de retour que l'app Android (`com.mamusique.app://callback`). Le `client_id` vient du secret
  `SB_CLIENT_ID`, sinon il se saisit sur l'écran de connexion.
- **Raccourcis** : touches multimédia, Ctrl+Espace (lecture/pause), Ctrl+←/→ (précédent/suivant), Ctrl+F (recherche).
- **Lancer en dev** : `./gradlew -p desktop run`.
