# MaMusique

App mobile perso (non publiée) qui utilise l'[API SB'Music](https://dev.sb-music.com/docs).
Faite avec Expo (React Native) + Expo Router.

## Fonctionnalités

- Connexion à ton compte SB'Music (OAuth 2.0 + PKCE, aucun serveur nécessaire)
- Accueil : nouveautés et écoutés récemment
- Recherche de titres, artistes et albums
- Pages album, artiste et playlist
- Bibliothèque : tes playlists et tes titres likés
- Lecteur : lecture / pause, suivant / précédent, barre de progression, like, mini-lecteur, lecture en arrière-plan

## Pas de serveur ?

Non. L'API utilise OAuth « Authorization Code + PKCE » : l'app est un client *public*,
elle n'a pas de `client_secret` à cacher. Les tokens sont stockés chiffrés sur le
téléphone (`expo-secure-store`) et rafraîchis automatiquement.

## Mise en route

1. **Crée l'app côté SB'Music** sur <https://dev.sb-music.com/dashboard> et récupère son `client_id`.
2. **Configure le projet** :
   ```bash
   npm install
   cp .env.example .env.local   # puis colle ton client_id dedans
   ```
3. **Lance l'app** :
   ```bash
   npx expo start
   ```
   Scanne le QR code avec **Expo Go** (Android / iOS).
4. **Déclare la Redirect URI** : l'écran de connexion affiche en bas l'URI exacte à
   ajouter dans le dashboard SB'Music.
   - Dans Expo Go elle ressemble à `exp://192.168.x.x:8081/--/callback` (elle change si ton IP change).
   - Dans un build de dev / APK, c'est toujours `mamusique://callback`.

## Ouvrir dans Android Studio

Le dossier `android/` est un vrai projet Android (généré par `npx expo prebuild`).

1. Une fois : `npm install` et crée `.env.local` (voir plus haut).
2. Dans un terminal à la racine, lance le serveur JS : `npx expo start`
   (en mode debug, l'app charge le code JavaScript depuis ce serveur).
3. Dans Android Studio : **File > Open** puis choisis le dossier `android/`
   (pas la racine du projet). Attends la fin de la synchro Gradle.
4. Branche ton S24 en USB (débogage USB activé) ou lance un émulateur, puis ▶ **Run 'app'**.

Raccourci sans ouvrir Android Studio : `npm run android` (compile, installe et lance l'app).

Pour un APK autonome (sans serveur JS) : `cd android && ./gradlew assembleRelease`,
le fichier sort dans `android/app/build/outputs/apk/release/`.

> Si tu modifies `app.json` (nom, icône, plugins…), régénère le dossier natif avec
> `npx expo prebuild --platform android --clean`. Tes modifs faites à la main dans
> `android/` seraient alors écrasées.

## Installer l'app sur ton téléphone (sans store)

Pour avoir une vraie app (icône, redirect URI fixe) :

```bash
npx eas-cli@latest build --profile preview --platform android   # produit un .apk à installer
```

Sur iPhone il faut un compte Apple Developer (ou `npx expo run:ios` depuis un Mac).

## ⚠️ Points à vérifier

- **iPhone et Ogg/Opus** : `/streams/:id` renvoie de l'Ogg/Opus. Android le lit nativement ;
  le lecteur d'iOS (AVPlayer) ne lit pas le conteneur Ogg, la lecture risque donc de
  ne pas marcher sur iPhone.
- **Formats de réponse** : la doc ne décrit que la réponse de `/search`. Le fichier
  `src/api/sb.ts` accepte plusieurs formes courantes ; si un écran reste vide, c'est
  là qu'il faut ajuster.
- **Limite de débit** : 40 requêtes / 30 s. La recherche est « debouncée » et l'app
  réessaie une fois après un `429`.

## Structure

```
src/
  app/                 écrans (Expo Router)
    login.tsx
    (tabs)/            Accueil, Recherche, Bibliothèque
    album/[id].tsx  artist/[id].tsx  playlist/[id].tsx
    player.tsx         lecteur plein écran
  api/                 client HTTP + fonctions SB'Music
  auth/                OAuth PKCE + stockage des tokens
  player/              file de lecture (expo-audio)
  components/
  config.ts            URLs, client_id, scopes
```

Commandes utiles : `npm start`, `npm run typecheck`.
