package com.ttroyal.mamusique.system

import java.io.File

/** Dossiers de l'app : %APPDATA%\MaMusique (réglages) et %LOCALAPPDATA%\MaMusique (cache). */
object AppDirs {
    private val isWindows = System.getProperty("os.name").lowercase().contains("win")

    val data: File by lazy {
        val base = System.getenv("APPDATA")?.takeIf { isWindows } ?: (System.getProperty("user.home") + "/.config")
        File(base, "MaMusique").apply { mkdirs() }
    }

    val cache: File by lazy {
        val base = System.getenv("LOCALAPPDATA")?.takeIf { isWindows } ?: (System.getProperty("user.home") + "/.cache")
        File(base, "MaMusique").apply { mkdirs() }
    }

    val windows get() = isWindows
}
