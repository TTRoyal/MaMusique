package com.ttroyal.mamusique.system

import java.io.File
import java.util.Properties

/** Réglages simples (volume, client_id saisi, etc.) dans %APPDATA%\MaMusique\settings.properties. */
object Settings {
    private val file get() = File(AppDirs.data, "settings.properties")
    private val props = Properties().apply {
        runCatching { if (file.exists()) file.inputStream().use { load(it) } }
    }

    @Synchronized fun get(key: String): String? = props.getProperty(key)

    @Synchronized fun put(key: String, value: String?) {
        if (value == null) props.remove(key) else props.setProperty(key, value)
        runCatching { file.outputStream().use { props.store(it, "MaMusique") } }
    }

    fun float(key: String, def: Float) = get(key)?.toFloatOrNull() ?: def
    fun bool(key: String, def: Boolean) = get(key)?.toBooleanStrictOrNull() ?: def
}
