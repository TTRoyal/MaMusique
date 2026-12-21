package com.ttroyal.mamusique.player

import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.auth.TokenStore
import com.ttroyal.mamusique.system.AppDirs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

/** Télécharge les flux audio (Ogg/Opus) dans un cache disque de 500 Mo. */
class StreamCache(private val http: OkHttpClient, private val tokens: TokenStore) {
    private val dir = File(AppDirs.cache, "streams").apply { mkdirs() }
    private val locks = ConcurrentHashMap<String, Mutex>()

    private fun fileFor(id: String) = File(dir, id.replace(Regex("[^A-Za-z0-9._-]"), "_") + ".ogg")

    fun cached(id: String): File? = fileFor(id).takeIf { it.exists() && it.length() > 0 }

    /** Renvoie le fichier du titre, en le téléchargeant si besoin. */
    suspend fun get(id: String): File = locks.getOrPut(id) { Mutex() }.withLock {
        cached(id)?.let { it.setLastModified(System.currentTimeMillis()); return it }
        withContext(Dispatchers.IO) {
            val token = tokens.validAccessToken() ?: throw IOException("Non connecté")
            val req = Request.Builder().url(SbApi.streamUrl(id)).header("Authorization", "Bearer $token").build()
            val out = fileFor(id)
            val tmp = File(dir, out.name + ".part")
            http.newCall(req).execute().use { res ->
                if (res.code == 401) tokens.refresh(token)
                if (!res.isSuccessful) throw IOException("Flux indisponible (HTTP ${res.code})")
                res.body.byteStream().use { input -> tmp.outputStream().use { input.copyTo(it, 64 * 1024) } }
            }
            if (!tmp.renameTo(out)) { out.delete(); tmp.renameTo(out) }
            evict()
            out
        }
    }

    private fun evict() {
        val files = dir.listFiles { f -> f.name.endsWith(".ogg") }?.sortedByDescending { it.lastModified() } ?: return
        var total = 0L
        for (f in files) {
            total += f.length()
            if (total > MAX_BYTES) f.delete()
        }
    }

    private companion object { const val MAX_BYTES = 500L * 1024 * 1024 }
}
