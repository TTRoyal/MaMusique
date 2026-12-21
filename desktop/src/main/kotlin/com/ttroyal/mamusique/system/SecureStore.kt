package com.ttroyal.mamusique.system

import com.sun.jna.platform.win32.Crypt32Util
import java.io.File
import java.util.Base64

/**
 * Petites valeurs sensibles (tokens) chiffrées avec la protection Windows (DPAPI) :
 * seul ton compte Windows peut les relire. Hors Windows, stockées telles quelles.
 */
object SecureStore {
    private fun file(key: String) = File(AppDirs.data, "$key.bin")

    @Synchronized
    fun get(key: String): String? = runCatching {
        val f = file(key)
        if (!f.exists()) return null
        val bytes = Base64.getDecoder().decode(f.readText().trim())
        val plain = if (AppDirs.windows) Crypt32Util.cryptUnprotectData(bytes) else bytes
        String(plain, Charsets.UTF_8)
    }.getOrNull()

    @Synchronized
    fun put(key: String, value: String?) {
        val f = file(key)
        if (value == null) { f.delete(); return }
        val bytes = value.toByteArray(Charsets.UTF_8)
        val enc = if (AppDirs.windows) Crypt32Util.cryptProtectData(bytes) else bytes
        val tmp = File(f.parentFile, f.name + ".tmp")
        tmp.writeText(Base64.getEncoder().encodeToString(enc))
        if (!tmp.renameTo(f)) { f.delete(); tmp.renameTo(f) }
    }
}
