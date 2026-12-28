import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// Le client_id SB'Music se met dans local.properties (jamais commité) :
//   sb.clientId=ton_client_id
// ou dans la variable d'environnement SB_CLIENT_ID.
val localProps = Properties().apply {
    val f = rootProject.file("local.properties")
    if (f.exists()) f.inputStream().use { load(it) }
}
val sbClientId: String = localProps.getProperty("sb.clientId") ?: System.getenv("SB_CLIENT_ID") ?: ""


// Numéro de build : fourni par GitHub Actions (100 + n° de run), 1 en local.
val buildNumber: Int = System.getenv("VERSION_CODE")?.toIntOrNull() ?: 1

// Canal du build : « prod » (branche main) ou « dev » (branche dev). Fourni par GitHub Actions.
val buildChannel: String = System.getenv("UPDATE_CHANNEL")?.takeIf { it == "dev" } ?: "prod"

// Kit de Discord, pour le statut (discord/DiscordStatus.kt). Il ne peut pas être publié : release.yml le
// pose ici avant de compiler. Sans lui, l'app est la même, sans statut Discord.
val discordKit = file("libs/discord_partner_sdk.aar")
val hasDiscord = discordKit.exists()

android {
    // Le lint « vital » ajoute ~1 min à chaque build release : on le garde pour Android Studio.
    lint { checkReleaseBuilds = false }

    namespace = "com.ttroyal.mamusique"

    // logos.txt, commun aux trois apps.
    sourceSets { getByName("main") { assets.srcDir("../web/public/radios") } }
    // Certaines libs (Coil, AndroidX) demandent l'API 37.1 au minimum.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "com.ttroyal.mamusique"
        minSdk = 26
        targetSdk = 36
        versionCode = buildNumber
        versionName = "1.0.$buildNumber"
        buildConfigField("String", "SB_CLIENT_ID", "\"$sbClientId\"")
        buildConfigField("String", "UPDATE_REPO", "\"TTRoyal/MaMusique\"")
        buildConfigField("String", "UPDATE_CHANNEL", "\"$buildChannel\"")
        buildConfigField("boolean", "DISCORD", "$hasDiscord")
        if (hasDiscord) externalNativeBuild { cmake { abiFilters("arm64-v8a"); arguments("-DANDROID_STL=none") } }
    }

    // Ancienne clé, publique : elle ne sert qu'aux builds locaux et d'étape intermédiaire. Les APK
    // publiés sont ensuite signés avec la vraie clé, gardée dans les secrets GitHub (sign-release.sh).
    // Un build local ne s'installe donc pas par-dessus une version publiée.
    signingConfigs {
        create("mamusique") {
            storeFile = file("mamusique.keystore")
            storePassword = "C6XQIfqNHYqe-G5YwhH5uPt7"
            keyAlias = "mamusique"
            keyPassword = "C6XQIfqNHYqe-G5YwhH5uPt7"
        }
    }

    buildTypes {
        debug {
            signingConfig = signingConfigs.getByName("mamusique")
        }
        release {
            // R8 enlève le code et les ressources des bibliothèques qui ne servent pas (18,5 → ~4 Mo).
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName("mamusique")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
        prefab = hasDiscord
    }

    if (hasDiscord) {
        externalNativeBuild { cmake { path = file("src/main/cpp/CMakeLists.txt") } }
        // Compressé dans l'APK, le kit pèse 4 Mo au lieu de 9. Gardé pour les téléphones 64 bits seulement.
        packaging {
            jniLibs {
                useLegacyPackaging = true
                excludes += listOf("armeabi-v7a", "x86", "x86_64").map { "lib/$it/libdiscord_partner_sdk.so" }
            }
        }
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.browser)
    implementation(libs.androidx.palette)

    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.material.icons)
    implementation(libs.compose.ui.tooling.preview)
    debugImplementation(libs.compose.ui.tooling)

    implementation(libs.media3.exoplayer)
    implementation(libs.media3.session)
    implementation(libs.media3.okhttp)
    implementation(libs.media3.database)
    implementation(libs.media3.datasource)

    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.coroutines.guava)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.okhttp)
    implementation(libs.zxing.core)
    implementation(libs.coil.compose)
    implementation(libs.coil.okhttp)
    if (hasDiscord) implementation(files(discordKit))
}
