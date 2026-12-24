# Les bibliothèques (Media3, OkHttp, Coil, Compose, kotlinx.serialization) apportent leurs propres règles.

# Le code de MaMusique est gardé en entier, sous ses vrais noms : il pèse peu (0,2 Mo), et ce qu'il
# enregistre ou reçoit d'Android (services, réglages, session) ne peut pas être retiré par erreur.
-keep class com.ttroyal.mamusique.** { *; }

# Erreurs lisibles dans les journaux.
-keepattributes SourceFile,LineNumberTable
