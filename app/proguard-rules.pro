# Les bibliothèques (Media3, OkHttp, Coil, Compose, kotlinx.serialization) apportent leurs propres règles.

# Le code de MaMusique est gardé en entier, sous ses vrais noms : il pèse peu (0,2 Mo), et ce qu'il
# enregistre ou reçoit d'Android (services, réglages, session) ne peut pas être retiré par erreur.
-keep class com.ttroyal.mamusique.** { *; }

# Kit Discord : il garde ses propres classes, dont certaines parlent de bibliothèques absentes ici.
-dontwarn com.discord.**
-dontwarn org.webrtc.**

# Erreurs lisibles dans les journaux.
-keepattributes SourceFile,LineNumberTable

# Android Auto se branche sur la session par l'ancien protocole MediaBrowserService : on garde
# Media3 session et ses classes de compatibilité entières, pour qu'aucune pièce lue de l'extérieur
# (Parcelable, AIDL, callbacks) ne soit retirée ou renommée par R8.
-keep class androidx.media3.session.** { *; }
-keep class android.support.v4.media.** { *; }
-keep class androidx.media.** { *; }
