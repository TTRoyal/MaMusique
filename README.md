<p align="center">
  <img src="docs/readme/apercu.webp" alt="MaMusique sur un ordinateur, avec une playlist ouverte, et sur un téléphone, avec le lecteur">
</p>

<p align="center">
  <a href="https://github.com/TTRoyal/MaMusique/releases/latest"><b>Android (APK)</b></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/TTRoyal/MaMusique/releases/latest/download/MaMusique.exe"><b>Windows (exe)</b></a>
  &nbsp;·&nbsp;
  <a href="https://mamusique-web.dev.tweastly.com"><b>Ouvrir le site</b></a>
</p>

MaMusique est un lecteur de musique branché sur [SB'Music](https://dev.sb-music.com/docs). Tu lances un titre
sur le PC, tu le continues sur le téléphone, et tes playlists, tes « J'aime » et tes réglages suivent.
C'est un projet perso, absent du Play Store. Il faut un compte SB'Music.

## Mode DJ

<img src="docs/readme/mode-dj.webp" alt="Le lecteur en mode DJ : deux platines passent d'un titre à l'autre">

L'app repère le tempo et la tonalité des deux titres, puis fabrique la transition : échange des basses, montée,
rembobinage, écho… Tu peux préférer un fondu classique, ou aucune transition, pour toute l'app ou playlist
par playlist.

## Soirée

<img src="docs/readme/soiree.webp" alt="Une soirée sur l'ordinateur, avec son QR code, et la page d'un invité sur son téléphone">

Affiche le QR code, sur ton écran ou sur la télé. Tes invités cherchent un titre et l'ajoutent depuis leur
navigateur. Tu choisis qui peut mettre en pause ou passer au suivant, et tes suggestions prennent le relais
quand la file est vide.

## Et le reste

<img src="docs/readme/telephone.webp" alt="Trois écrans de téléphone : une playlist personnalisée, les paroles et le bilan du mois">

- **Playlists à ton goût** : cover dessinée ou photo, couleur, description et transition pour chacune.
- **Paroles** qui défilent avec la musique, quand elles existent sur [LRCLIB](https://lrclib.net).
- **Un mix du jour** et une suite automatique, calculés à partir de ce que tu écoutes et de ce que tu passes.
- **Une seule musique à la fois** : tous tes appareils la voient, et chacun peut la piloter.
- **Radios en direct et podcasts**, avec reprise de l'épisode là où tu l'as laissé.
- **Android Auto**, écran verrouillé et casque Bluetooth sur le téléphone.
- **Bilan du mois et récap de l'année**, avec une empreinte dessinée par tes heures d'écoute *(bêta)*.
- **Minuteur de sommeil** : le son baisse doucement, puis s'arrête *(bêta)*.
- **Statut Discord** avec le titre en cours, sur PC *(bêta)*.

## Installer

| | Comment faire | Mises à jour |
| --- | --- | --- |
| **Android** 8 ou plus | Télécharge l'APK de la [dernière version](https://github.com/TTRoyal/MaMusique/releases/latest) et autorise l'installation. | L'app te propose la nouvelle version. |
| **Windows** | Lance [`MaMusique.exe`](https://github.com/TTRoyal/MaMusique/releases/latest/download/MaMusique.exe), il s'installe tout seul. Si Windows le bloque : *Informations complémentaires*, puis *Exécuter quand même*. | L'app se met à jour toute seule. |
| **Web** | Ouvre [le site](https://mamusique-web.dev.tweastly.com), puis choisis *Installer* dans le navigateur si tu veux une icône. | Au lancement suivant. |

Les nouveautés arrivent d'abord en **bêta**. Pour les essayer, change de canal dans les réglages de l'app.

Raccourcis sur PC : <kbd>Ctrl</kbd>+<kbd>Espace</kbd> lecture ou pause, <kbd>Ctrl</kbd>+<kbd>←</kbd> / <kbd>→</kbd>
titre précédent ou suivant, <kbd>Ctrl</kbd>+<kbd>F</kbd> recherche, <kbd>F11</kbd> plein écran.

## Pour les développeurs

| Dossier | Contenu | Technique |
| --- | --- | --- |
| [`app/`](app) | App Android | Kotlin, Jetpack Compose, Media3 ExoPlayer |
| [`pc/`](pc) | App Windows | Rust, egui |
| [`web/`](web/README.md) | Site installable | JavaScript sans compilation, petit serveur Node |
| [`server/`](server/README.md) | Synchro, soirées et bilan | Rust, axum, PostgreSQL |
| `desktop/` | Ancienne app PC, remplacée par `pc/` | Kotlin |

### Lancer le projet

1. Crée une application sur le [tableau de bord SB'Music](https://dev.sb-music.com/dashboard) et note son `client_id`.
2. Ajoute les adresses de retour : `com.mamusique.app://callback` pour Android et PC, `https://<ton-site>/callback` pour le web.
3. Lance l'app de ton choix :

```sh
# Android : ajoute « sb.clientId=ton_client_id » dans local.properties, puis lance depuis Android Studio, ou :
./gradlew installDebug

# PC : sans SB_CLIENT_ID, l'app demande le client_id à la connexion
SB_CLIENT_ID=ton_client_id cargo run --release --manifest-path pc/Cargo.toml

# Web : http://localhost:3000
cd web && SB_CLIENT_ID=ton_client_id npm start
```

La connexion utilise OAuth 2.0 avec PKCE : il n'y a aucun secret dans les apps. Le serveur MaMusique ne sert qu'à
partager tes données entre appareils, et il n'accepte par défaut qu'un seul compte (`MAX_USERS`).

### Trois apps, une seule version

Chaque modification se fait sur Android, PC **et** web. Un push sur `dev` sort une bêta (`beta-N`), un push sur
`main` sort une version stable (`build-N`). [`release.yml`](.github/workflows/release.yml) publie l'APK, l'exe et
le site sous le même numéro. Commence le titre du commit par `Android :`, `PC :` ou `Web :` si une seule app est
touchée.

Chaque modification visible s'annonce par une phrase courte dans le corps du commit, une ligne chacune. Les apps les
listent dans « Nouveautés » ([`notes.mjs`](.github/notes.mjs)). Sans ligne `Note`, c'est le titre qui est affiché.

```
Note : minuteur de sommeil dans le lecteur
Note Android : la fenêtre de mise à jour disparaît
Note PC et Web : barre de volume plus large
```

Secrets du dépôt : `SB_CLIENT_ID`, `ANDROID_KEYSTORE` (fichier .p12 en base64) et `ANDROID_KEYSTORE_PASSWORD`.

> [!IMPORTANT]
> Garde une copie de la clé de signature Android. Sans elle, aucune mise à jour ne peut s'installer sans
> désinstaller l'app. Un build local n'a pas la même clé que les versions publiées : désinstalle l'une avant
> d'installer l'autre.

## Crédits

Police [Manrope](FONT-LICENSE-Manrope.txt), sous licence SIL Open Font License 1.1. Les titres, artistes et
pochettes des images de cette page sont inventés.
