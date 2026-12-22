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

// Token GitHub en lecture seule (repo privé) pour vérifier les mises à jour. Voir README.
// Sinon celui du secret UPDATE_TOKEN injecté par GitHub Actions (APK de la CI prêts à se mettre à jour).
val ghToken: String = localProps.getProperty("gh.token") ?: System.getenv("UPDATE_TOKEN")?.trim().orEmpty()

// Numéro de build : fourni par GitHub Actions (100 + n° de run), 1 en local.
val buildNumber: Int = System.getenv("VERSION_CODE")?.toIntOrNull() ?: 1

// Canal du build : « prod » (branche main) ou « dev » (branche dev). Fourni par GitHub Actions.
val buildChannel: String = System.getenv("UPDATE_CHANNEL")?.takeIf { it == "dev" } ?: "prod"

android {
    // Le lint « vital » ajoute ~1 min à chaque build release : on le garde pour Android Studio.
    lint { checkReleaseBuilds = false }

    namespace = "com.ttroyal.mamusique"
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
        buildConfigField("String", "GH_TOKEN", "\"$ghToken\"")
        buildConfigField("String", "UPDATE_REPO", "\"TTRoyal/MaMusique\"")
        buildConfigField("String", "UPDATE_CHANNEL", "\"$buildChannel\"")
    }

    // Une seule clé de signature, partagée par Android Studio et GitHub Actions : sans ça,
    // Android refuserait d'installer une mise à jour par-dessus l'app (signature différente).
    // App perso dans un repo privé : la clé est commitée exprès.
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
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("mamusique")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    testOptions { unitTests { isIncludeAndroidResources = true; all { it.maxHeapSize = "3g"; it.testLogging { exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL; events("passed", "failed") } } } }
    buildFeatures {
        compose = true
        buildConfig = true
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
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.18.1")
    testImplementation(platform(libs.compose.bom))
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
