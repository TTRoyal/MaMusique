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

## Installer l'APK sans Android Studio

Chaque push lance le workflow GitHub Actions **Build APK**, qui produit un APK téléchargeable
dans l'onglet *Actions* du repo (artefact `MaMusique-apk`).
Pour que cet APK contienne ton `client_id`, ajoute-le comme secret du repo :
*Settings > Secrets and variables > Actions > New repository secret*, nom `SB_CLIENT_ID`.

En local : `./gradlew assembleRelease`, l'APK sort dans `app/build/outputs/apk/release/`.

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
