package com.ttroyal.mamusique.update

import com.ttroyal.mamusique.BuildInfo
import com.ttroyal.mamusique.system.AppDirs
import com.ttroyal.mamusique.system.SecureStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.IOException

data class UpdateInfo(val build: Int, val notes: String, val assetId: Long, val size: Long)

sealed interface UpdateState {
    data object Idle : UpdateState
    data object NoToken : UpdateState
    data class Downloading(val info: UpdateInfo, val progress: Float) : UpdateState
    /** Installeur téléchargé : installé à la fermeture de l'app, ou tout de suite via « Redémarrer ». */
    data class Ready(val info: UpdateInfo, val file: File) : UpdateState
    data class Failed(val message: String) : UpdateState
}

/**
 * Mises à jour automatiques depuis les releases GitHub « pc-build-N » (workflow « Build PC »).
 * Toutes les 2 h : vérifie, télécharge l'installeur en arrière-plan, puis l'installe quand
 * on ferme MaMusique (ou tout de suite si on clique sur « Redémarrer »).
 */
class Updater(private val http: OkHttpClient) {
    private val json = Json { ignoreUnknownKeys = true }
    private val api = "https://api.github.com/repos/${BuildInfo.UPDATE_REPO}"
    private val dir = File(AppDirs.cache, "updates").apply { mkdirs() }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val mutex = Mutex()

    private val _state = MutableStateFlow<UpdateState>(UpdateState.Idle)
    val state: StateFlow<UpdateState> = _state.asStateFlow()

    val currentBuild: Int get() = BuildInfo.BUILD

    /** Token GitHub en lecture seule (repo privé) : celui du build, sinon celui saisi dans l'app. */
    fun token(): String? {
        val built = BuildInfo.GH_TOKEN
        if (built.isNotBlank()) {
            if (SecureStore.get(KEY_TOKEN) != built) SecureStore.put(KEY_TOKEN, built)
            return built
        }
        return SecureStore.get(KEY_TOKEN)?.takeIf { it.isNotBlank() }
    }

    fun setToken(t: String?) {
        SecureStore.put(KEY_TOKEN, t?.trim()?.ifBlank { null })
        scope.launch { checkAndDownload() }
    }

    fun start() {
        // Les anciens installeurs ne servent plus.
        dir.listFiles()?.filter { f -> f.name.removePrefix("MaMusique-").removeSuffix(".msi").toIntOrNull()?.let { it <= currentBuild } ?: true }
            ?.forEach { it.delete() }
        scope.launch {
            delay(5_000)
            while (true) {
                checkAndDownload()
                delay(2 * 60 * 60 * 1000L)
            }
        }
    }

    /** Vérifie s'il y a plus récent et télécharge l'installeur. */
    suspend fun checkAndDownload() = mutex.withLock {
        if (_state.value is UpdateState.Ready) return@withLock
        val token = token() ?: run { _state.value = UpdateState.NoToken; return@withLock }
        try {
            val info = latest(token) ?: run { _state.value = UpdateState.Idle; return@withLock }
            val file = File(dir, "MaMusique-${info.build}.msi")
            if (!(file.exists() && (info.size <= 0 || file.length() == info.size))) download(token, info, file)
            _state.value = UpdateState.Ready(info, file)
        } catch (e: Exception) {
            _state.value = UpdateState.Failed(e.message ?: "Erreur réseau")
        }
    }

    private fun latest(token: String): UpdateInfo? {
        val req = Request.Builder()
            .url("$api/releases?per_page=40")
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", "Bearer $token")
            .build()
        http.newCall(req).execute().use { res ->
            if (res.code == 401 || res.code == 404) throw IOException("Token GitHub refusé (${res.code})")
            if (!res.isSuccessful) throw IOException("GitHub ${res.code}")
            val list = json.parseToJsonElement(res.body.string()) as JsonArray
            return list.mapNotNull { el ->
                val o = el as? JsonObject ?: return@mapNotNull null
                val build = o["tag_name"]?.jsonPrimitive?.content?.takeIf { it.startsWith(TAG_PREFIX) }
                    ?.removePrefix(TAG_PREFIX)?.toIntOrNull() ?: return@mapNotNull null
                val asset = (o["assets"] as? JsonArray)?.firstOrNull { a ->
                    (a as? JsonObject)?.get("name")?.jsonPrimitive?.content?.endsWith(".msi") == true
                } as? JsonObject ?: return@mapNotNull null
                UpdateInfo(
                    build = build,
                    notes = o["body"]?.jsonPrimitive?.content.orEmpty().trim(),
                    assetId = asset["id"]?.jsonPrimitive?.longOrNull ?: return@mapNotNull null,
                    size = asset["size"]?.jsonPrimitive?.longOrNull ?: 0L,
                )
            }.maxByOrNull { it.build }?.takeIf { it.build > currentBuild }
        }
    }

    private suspend fun download(token: String, info: UpdateInfo, file: File) = withContext(Dispatchers.IO) {
        _state.value = UpdateState.Downloading(info, 0f)
        val req = Request.Builder()
            .url("$api/releases/assets/${info.assetId}")
            .header("Accept", "application/octet-stream")
            .header("Authorization", "Bearer $token")
            .build()
        val tmp = File(dir, file.name + ".part")
        // OkHttp suit la redirection vers le stockage GitHub et y retire le header Authorization.
        http.newCall(req).execute().use { res ->
            if (!res.isSuccessful) throw IOException("Téléchargement impossible (${res.code})")
            val total = res.body.contentLength().takeIf { it > 0 } ?: info.size
            res.body.byteStream().use { input ->
                tmp.outputStream().use { out ->
                    val buf = ByteArray(256 * 1024)
                    var done = 0L
                    var last = 0f
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        done += n
                        val p = if (total > 0) done.toFloat() / total else 0f
                        if (p - last > 0.01f) { last = p; _state.value = UpdateState.Downloading(info, p) }
                    }
                }
            }
        }
        if (!tmp.renameTo(file)) { file.delete(); tmp.renameTo(file) || throw IOException("Écriture impossible") }
    }

    /**
     * Lance l'installation une fois MaMusique fermée. [relaunch] : rouvre l'app ensuite
     * (bouton « Redémarrer ») ; sinon installation silencieuse à la fermeture.
     */
    fun installOnExit(relaunch: Boolean): Boolean {
        val ready = _state.value as? UpdateState.Ready ?: return false
        if (!AppDirs.windows) return false
        val pid = ProcessHandle.current().pid()
        val msi = ready.file.absolutePath.replace("'", "''")
        val exe = System.getProperty("jpackage.app-path")?.replace("'", "''")
        val mode = if (relaunch) "/passive" else "/quiet"
        val script = buildString {
            append("Wait-Process -Id $pid -ErrorAction SilentlyContinue; ")
            append("Start-Process msiexec.exe -ArgumentList '/i','\"$msi\"','$mode','/norestart' -Wait; ")
            if (relaunch && exe != null) append("Start-Process '$exe'")
        }
        return runCatching {
            ProcessBuilder("powershell.exe", "-NoProfile", "-WindowStyle", "Hidden", "-Command", script).start()
            true
        }.getOrDefault(false)
    }

    private companion object {
        const val KEY_TOKEN = "gh_token"
        const val TAG_PREFIX = "pc-build-"
    }
}
