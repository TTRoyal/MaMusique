import org.jetbrains.compose.desktop.application.dsl.TargetFormat
import java.util.Properties

plugins {
    kotlin("jvm") version "2.5.0"
    kotlin("plugin.compose") version "2.5.0"
    kotlin("plugin.serialization") version "2.5.0"
    id("org.jetbrains.compose") version "1.13.0"
}

// Mêmes réglages que l'app Android : local.properties à la racine du repo (jamais commité)
//   sb.clientId=ton_client_id
//   gh.token=token GitHub en lecture seule (mises à jour)
// ou variables d'environnement SB_CLIENT_ID / UPDATE_TOKEN (GitHub Actions).
val localProps = Properties().apply {
    val f = rootProject.file("../local.properties")
    if (f.exists()) f.inputStream().use { load(it) }
}
val sbClientId: String = localProps.getProperty("sb.clientId") ?: System.getenv("SB_CLIENT_ID") ?: ""
val ghToken: String = localProps.getProperty("gh.token") ?: System.getenv("UPDATE_TOKEN") ?: ""

// Numéro de build : 100 + n° de run GitHub Actions, 1 en local.
val buildNumber: Int = System.getenv("PC_BUILD")?.toIntOrNull() ?: 1

// Natifs FFmpeg : Windows pour l'installeur, la plateforme courante pour `run` en local.
val ffmpegPlatform: String = (findProperty("ffmpeg.platform") as String?) ?: run {
    val os = System.getProperty("os.name").lowercase()
    when {
        "win" in os -> "windows-x86_64"
        "mac" in os -> if (System.getProperty("os.arch") == "aarch64") "macosx-arm64" else "macosx-x86_64"
        else -> "linux-x86_64"
    }
}



// JavaFX (fenêtre de connexion intégrée) : mêmes plateformes que FFmpeg.
val fxPlatform: String = when {
    ffmpegPlatform.startsWith("windows") -> "win"
    ffmpegPlatform == "macosx-arm64" -> "mac-aarch64"
    ffmpegPlatform.startsWith("macosx") -> "mac"
    else -> "linux"
}

dependencies {
    implementation(compose.desktop.currentOs)
    implementation(compose.material3)
    implementation(compose.materialIconsExtended)
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-swing:1.11.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
    implementation("com.squareup.okhttp3:okhttp:5.5.1")
    implementation("io.coil-kt.coil3:coil-compose:3.7.0")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.7.0")
    implementation("net.java.dev.jna:jna-platform:5.19.1")
    // Décodage Ogg/Opus (flux SB'Music) via FFmpeg.
    implementation("org.bytedeco:javacv:1.5.14") { isTransitive = false }
    implementation("org.bytedeco:javacpp:1.5.14")
    implementation("org.bytedeco:ffmpeg:8.1.2-1.5.14")
    runtimeOnly("org.bytedeco:javacpp:1.5.14:$ffmpegPlatform")
    runtimeOnly("org.bytedeco:ffmpeg:8.1.2-1.5.14:$ffmpegPlatform")
    for (m in listOf("base", "graphics", "controls", "media", "web")) {
        implementation("org.openjfx:javafx-$m:21.0.13:$fxPlatform")
    }
}

// Constantes de build (client_id, token de mise à jour, n° de build) générées dans BuildInfo.kt.
val genDir = layout.buildDirectory.dir("generated/buildinfo")
val genBuildInfo by tasks.registering {
    val out = genDir
    val values = mapOf("id" to sbClientId, "tok" to ghToken, "build" to buildNumber.toString())
    inputs.properties(values)
    outputs.dir(out)
    doLast {
        fun q(s: String) = "\"" + s.replace("\\", "\\\\").replace("\"", "\\\"").replace("$", "\\$") + "\""
        val f = out.get().file("com/ttroyal/mamusique/BuildInfo.kt").asFile
        f.parentFile.mkdirs()
        f.writeText(
            """
            |package com.ttroyal.mamusique
            |
            |internal object BuildInfo {
            |    const val SB_CLIENT_ID = ${q(values["id"]!!)}
            |    const val GH_TOKEN = ${q(values["tok"]!!)}
            |    const val BUILD = ${values["build"]}
            |    const val UPDATE_REPO = "TTRoyal/MaMusique"
            |}
            """.trimMargin(),
        )
    }
}
sourceSets.main { kotlin.srcDir(genDir) }
tasks.named("compileKotlin") { dependsOn(genBuildInfo) }

compose.desktop {
    application {
        mainClass = "com.ttroyal.mamusique.MainKt"
        jvmArgs += listOf("-Xmx768m", "-Dfile.encoding=UTF-8")
        nativeDistributions {
            targetFormats(TargetFormat.Msi)
            packageName = "MaMusique"
            packageVersion = "1.0.$buildNumber"
            description = "MaMusique pour PC"
            vendor = "Mathéo"
            includeAllModules = true
            windows {
                // Ne jamais changer : c'est ce qui permet à une nouvelle version de remplacer l'ancienne.
                upgradeUuid = "6f0d3d2e-8a4b-4f6e-9b1c-2d7a5e9c4b11"
                perUserInstall = true
                dirChooser = false
                shortcut = true
                menu = true
                menuGroup = "MaMusique"
                iconFile.set(project.file("icon.ico"))
            }
        }
    }
}
