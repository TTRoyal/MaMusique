package com.ttroyal.mamusique.update

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import android.widget.Toast
import com.ttroyal.mamusique.BuildConfig
import com.ttroyal.mamusique.auth.SecurePrefs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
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

data class UpdateInfo(
    val build: Int,
    val notes: String,
    val assetId: Long,
    val size: Long,
)

/**
 * Mises à jour depuis les releases GitHub du repo (publiées par le workflow « Build APK »
 * à chaque push). Le repo étant privé, il faut un token GitHub en lecture seule.
 */
class Updater(private val context: Context, private val http: OkHttpClient) {
    private val prefs = SecurePrefs(context, "update")
    private val json = Json { ignoreUnknownKeys = true }
    private val api = "https://api.github.com/repos/${BuildConfig.UPDATE_REPO}"

    /**
     * Token : celui de local.properties (build Android Studio), mémorisé dans l'app pour que
     * les versions installées ensuite depuis GitHub (compilées sans token) le gardent.
     */
    private fun token(): String? {
        val built = BuildConfig.GH_TOKEN
        if (built.isNotBlank()) {
            if (prefs.getString(KEY_TOKEN) != built) prefs.putString(KEY_TOKEN, built)
            return built
        }
        return prefs.getString(KEY_TOKEN)?.takeIf { it.isNotBlank() }
    }

    val currentBuild: Int get() = BuildConfig.VERSION_CODE

    /** Mise à jour téléchargée et prête à installer (null s'il n'y en a pas). */
    val ready = MutableStateFlow<Pair<UpdateInfo, File>?>(null)
    private val checking = Mutex()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /**
     * Recherche automatique : tout de suite, puis toutes les 15 minutes tant que l'app tourne
     * (même en arrière-plan pendant l'écoute). Le téléchargement se fait sans couper la musique.
     */
    fun startAutoCheck() {
        scope.launch {
            while (isActive) {
                checkAndDownload()
                delay(15 * 60 * 1000L)
            }
        }
    }

    /** Vérifie puis télécharge la mise à jour si besoin. Sans effet si une vérif est déjà en cours. */
    suspend fun checkAndDownload() {
        if (!checking.tryLock()) return
        try {
            val info = check() ?: return
            if (ready.value?.first?.build == info.build) return
            runCatching { download(info) }
                .onSuccess { ready.value = info to it }
                .onFailure { Log.w(TAG, "Téléchargement de la mise à jour impossible", it) }
        } finally {
            checking.unlock()
        }
    }

    /** Renvoie la mise à jour disponible, ou null (pas plus récente, pas de token, erreur). */
    suspend fun check(): UpdateInfo? = withContext(Dispatchers.IO) {
        val token = token() ?: run {
            Log.i(TAG, "Pas de token GitHub (gh.token) : vérification des mises à jour désactivée")
            return@withContext null
        }
        runCatching {
            val req = Request.Builder()
                .url("$api/releases/latest")
                .header("Accept", "application/vnd.github+json")
                .header("Authorization", "Bearer $token")
                .build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) throw IOException("GitHub ${res.code}")
                val o = json.parseToJsonElement(res.body.string()) as JsonObject
                val build = o["tag_name"]?.jsonPrimitive?.content?.removePrefix("build-")?.toIntOrNull() ?: return@use null
                if (build <= currentBuild) return@use null
                val asset = (o["assets"] as? JsonArray)?.firstOrNull { el ->
                    (el as? JsonObject)?.get("name")?.jsonPrimitive?.content?.endsWith(".apk") == true
                } as? JsonObject ?: return@use null
                UpdateInfo(
                    build = build,
                    notes = o["body"]?.jsonPrimitive?.content.orEmpty().trim(),
                    assetId = asset["id"]?.jsonPrimitive?.longOrNull ?: return@use null,
                    size = asset["size"]?.jsonPrimitive?.longOrNull ?: 0L,
                )
            }
        }.onFailure { Log.w(TAG, "Vérification des mises à jour impossible", it) }.getOrNull()
    }

    /** Android doit autoriser MaMusique à installer des applications. */
    fun canInstall(): Boolean = context.packageManager.canRequestPackageInstalls()

    fun openInstallPermissionSettings() {
        context.startActivity(
            Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    private fun apkFile(info: UpdateInfo) = File(File(context.cacheDir, "updates"), "MaMusique-${info.build}.apk")

    /**
     * Télécharge l'APK en arrière-plan (la musique continue). Renvoie le fichier prêt à
     * installer ; un téléchargement déjà complet n'est pas refait.
     */
    suspend fun download(info: UpdateInfo): File = withContext(Dispatchers.IO) {
        val file = apkFile(info)
        if (file.exists() && (info.size <= 0 || file.length() == info.size)) return@withContext file
        file.parentFile?.let { dir -> dir.mkdirs(); dir.listFiles()?.forEach { it.delete() } }
        val token = token() ?: throw IOException("Token GitHub manquant")
        val req = Request.Builder()
            .url("$api/releases/assets/${info.assetId}")
            .header("Accept", "application/octet-stream")
            .header("Authorization", "Bearer $token")
            .build()
        val part = File(file.parentFile, file.name + ".part")
        // OkHttp suit la redirection vers le stockage GitHub et y retire le header Authorization.
        http.newCall(req).execute().use { res ->
            if (!res.isSuccessful) throw IOException("Téléchargement impossible (${res.code})")
            res.body.byteStream().use { input -> part.outputStream().use { input.copyTo(it, 64 * 1024) } }
        }
        if (!part.renameTo(file)) throw IOException("Écriture de la mise à jour impossible")
        file
    }

    /** Installe l'APK téléchargé (Android ferme puis met à jour l'app). */
    suspend fun install(file: File) = withContext(Dispatchers.IO) {
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val sessionId = installer.createSession(params)
        try {
            installer.openSession(sessionId).use { session ->
                session.openWrite("MaMusique.apk", 0, file.length()).use { out ->
                    file.inputStream().use { it.copyTo(out, 64 * 1024) }
                    session.fsync(out)
                }
                val intent = Intent(context, InstallResultReceiver::class.java)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                session.commit(PendingIntent.getBroadcast(context, sessionId, intent, flags).intentSender)
            }
        } catch (e: Exception) {
            runCatching { installer.abandonSession(sessionId) }
            throw e
        }
    }

    private companion object {
        const val TAG = "Updater"
        const val KEY_TOKEN = "gh_token"
    }
}

/** Reçoit le résultat de l'installation : affiche la confirmation d'Android si besoin. */
class InstallResultReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirm = if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                else intent.getParcelableExtra(Intent.EXTRA_INTENT)
                confirm?.let { context.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            }
            PackageInstaller.STATUS_SUCCESS -> {}
            else -> {
                val msg = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "erreur inconnue"
                Toast.makeText(context, "Mise à jour impossible : $msg", Toast.LENGTH_LONG).show()
            }
        }
    }
}
