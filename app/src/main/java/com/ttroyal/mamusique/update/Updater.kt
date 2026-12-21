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
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.File
import java.io.IOException

data class UpdateInfo(
    val build: Int,
    val notes: String,
    val assetId: Long,
    val size: Long,
)

/**
 * Canal de mises à jour : Prod (branche main, releases build-N) ou Bêta (branche dev,
 * pré-releases beta-N), communes avec l'exe PC. Le numéro est celui en fin de tag.
 */
enum class UpdateChannel(val key: String, val label: String) {
    PROD("prod", "Prod"),
    DEV("dev", "Bêta");

    companion object {
        fun of(key: String?) = entries.firstOrNull { it.key == key }
        val built: UpdateChannel get() = of(BuildConfig.UPDATE_CHANNEL) ?: PROD
    }
}

/**
 * Mises à jour depuis les releases GitHub du repo (publiées par le workflow « Build APK »
 * à chaque push sur main ou dev). Le repo étant privé, il faut un token GitHub en lecture seule.
 * Les numéros de build sont communs aux deux canaux. Changer de canal installe la dernière
 * version de l'autre canal ; si elle est plus ancienne (Android refuse de revenir en arrière),
 * l'app fait recompiler la branche du canal par GitHub (requestBuild).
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

    /** Canal choisi (menu de l'avatar), sinon celui du build installé. */
    val channel = MutableStateFlow(UpdateChannel.of(prefs.getString(KEY_CHANNEL)) ?: UpdateChannel.built)

    /** Change de canal : oublie une mise à jour déjà téléchargée et cherche tout de suite. */
    fun setChannel(c: UpdateChannel) {
        if (channel.value == c) return
        prefs.putString(KEY_CHANNEL, c.key)
        channel.value = c
        ready.value = null
        scope.launch {
            val found = check()
            if (found != null) checkAndDownload()
            // Rien de plus récent dans ce canal : Android refuse de revenir à un build plus ancien.
            // On demande donc à GitHub de recompiler la branche du canal : le nouveau build porte
            // un numéro plus grand que tout ce qui existe et s'installe normalement (~5 min).
            else if (channel.value == c && c != UpdateChannel.built) requestBuild(c)
        }
    }

    /**
     * Lance le workflow Release sur la branche du canal (main pour Prod, dev pour Bêta).
     * Demande un token GitHub avec le droit « Actions : lecture et écriture ».
     */
    private suspend fun requestBuild(c: UpdateChannel) = withContext(Dispatchers.IO) {
        val token = token() ?: return@withContext
        val branch = if (c == UpdateChannel.PROD) "main" else "dev"
        runCatching {
            val body = """{"ref":"$branch"}""".toRequestBody("application/json".toMediaType())
            val req = Request.Builder()
                .url("$api/actions/workflows/release.yml/dispatches")
                .header("Accept", "application/vnd.github+json")
                .header("Authorization", "Bearer $token")
                .post(body)
                .build()
            http.newCall(req).execute().use { res ->
                status.value = when {
                    res.isSuccessful -> "Version ${c.label} en préparation sur GitHub (~5 min), elle s'installera ensuite"
                    res.code == 403 || res.code == 404 ->
                        "Le token GitHub n'a pas le droit Actions (écriture) : la version ${c.label} viendra au prochain build"
                    else -> "Préparation de la version ${c.label} impossible (GitHub ${res.code})"
                }
            }
        }.onFailure { status.value = "Préparation de la version ${c.label} impossible : ${it.message}" }
    }

    /** Mise à jour téléchargée et prête à installer (null s'il n'y en a pas). */
    val ready = MutableStateFlow<Pair<UpdateInfo, File>?>(null)

    /** Résultat de la dernière vérification, affiché dans le menu de l'avatar. */
    val status = MutableStateFlow("Pas encore vérifié")

    /** Incrémenté à chaque recherche manuelle : la fenêtre « Plus tard » se réaffiche. */
    val manualChecks = MutableStateFlow(0)

    /** Recherche demandée depuis le menu. */
    fun checkNow() {
        manualChecks.value++
        scope.launch { checkAndDownload() }
    }
    private val checking = Mutex()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /**
     * Recherche automatique : tout de suite, puis toutes les 15 minutes tant que l'app tourne
     * (même en arrière-plan pendant l'écoute). Le téléchargement se fait sans couper la musique.
     */
    private class EtagCache(val etag: String, val channel: UpdateChannel, val best: UpdateInfo?)
    @Volatile private var etagCache: EtagCache? = null
    @Volatile private var backoffUntil = 0L
    private var foregroundJob: kotlinx.coroutines.Job? = null

    /**
     * App au premier plan : vérification toutes les 5 s (requêtes ETag, gratuites quand rien
     * n'a changé), pour qu'une mise à jour apparaisse sur l'accueil dès sa sortie.
     */
    fun setForeground(foreground: Boolean) {
        foregroundJob?.cancel()
        foregroundJob = null
        if (!foreground) return
        foregroundJob = scope.launch {
            while (isActive) {
                if (System.currentTimeMillis() >= backoffUntil) checkAndDownload()
                delay(5_000)
            }
        }
    }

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
            status.value = "Recherche…"
            val info = check() ?: return
            if (ready.value?.first?.build == info.build) {
                status.value = "Build ${info.build} prête à installer"
                return
            }
            status.value = "Téléchargement du build ${info.build}…"
            runCatching { download(info) }
                .onSuccess { ready.value = info to it; status.value = "Build ${info.build} prête à installer" }
                .onFailure {
                    Log.w(TAG, "Téléchargement de la mise à jour impossible", it)
                    status.value = "Téléchargement impossible : ${it.message}"
                }
        } finally {
            checking.unlock()
        }
    }

    /** Renvoie la mise à jour disponible, ou null (pas plus récente, pas de token, erreur). */
    suspend fun check(): UpdateInfo? = withContext(Dispatchers.IO) {
        val token = token() ?: run {
            Log.i(TAG, "Pas de token GitHub (gh.token) : vérification des mises à jour désactivée")
            status.value = "Pas de token GitHub : réinstalle depuis Android Studio une fois"
            return@withContext null
        }
        runCatching {
            val prodOnly = channel.value == UpdateChannel.PROD
            // Requête conditionnelle (ETag) : un 304 « rien de neuf » ne compte pas dans la limite GitHub,
            // ce qui permet de vérifier toutes les quelques secondes quand l'app est ouverte.
            val cached = etagCache?.takeIf { it.channel == channel.value }
            val req = Request.Builder()
                .url("$api/releases?per_page=100")
                .header("Accept", "application/vnd.github+json")
                .header("Authorization", "Bearer $token")
                .apply { cached?.let { header("If-None-Match", it.etag) } }
                .build()
            http.newCall(req).execute().use { res ->
                if (res.code == 304 && cached != null) return@use cached.best?.takeIf { it.build > currentBuild }
                if (res.code == 403 || res.code == 429) {
                    backoffUntil = System.currentTimeMillis() + 60_000
                    throw IOException("GitHub ${res.code} (limite atteinte, nouvel essai dans 1 min)")
                }
                if (!res.isSuccessful) throw IOException("GitHub ${res.code}")
                val etag = res.header("ETag")
                val list = json.parseToJsonElement(res.body.string()) as? JsonArray ?: return@use null
                list.mapNotNull { el ->
                    val o = el as? JsonObject ?: return@mapNotNull null
                    val tag = o["tag_name"]?.jsonPrimitive?.content ?: return@mapNotNull null
                    // Canal décidé par le drapeau « pre-release » de GitHub, pas par le nom du tag :
                    // Prod = releases normales, Bêta = toutes (une prod plus récente vaut aussi pour la bêta).
                    if (o["draft"]?.jsonPrimitive?.content == "true") return@mapNotNull null
                    if (prodOnly && o["prerelease"]?.jsonPrimitive?.content == "true") return@mapNotNull null
                    val build = Regex("(\\d+)$").find(tag)?.value?.toIntOrNull() ?: return@mapNotNull null
                    val asset = (o["assets"] as? JsonArray)?.firstOrNull { a ->
                        (a as? JsonObject)?.get("name")?.jsonPrimitive?.content?.endsWith(".apk") == true
                    } as? JsonObject ?: return@mapNotNull null
                    UpdateInfo(
                        build = build,
                        notes = platformNotes(o["body"]?.jsonPrimitive?.content.orEmpty(), "Android"),
                        assetId = asset["id"]?.jsonPrimitive?.longOrNull ?: return@mapNotNull null,
                        size = asset["size"]?.jsonPrimitive?.longOrNull ?: 0L,
                    )
                }.maxByOrNull { it.build }.also { best ->
                    etagCache = etag?.let { EtagCache(it, channel.value, best) }
                    if (best == null || best.build <= currentBuild) status.value = "À jour (build $currentBuild)"
                }?.takeIf { it.build > currentBuild }
            }
        }.onFailure {
            Log.w(TAG, "Vérification des mises à jour impossible", it)
            status.value = "Vérification impossible : ${it.message}"
        }.getOrNull()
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
        const val KEY_CHANNEL = "channel"
    }
}

/** Notes d'une release commune PC + Android : seulement la section « ## <titre> » si elle existe. */
internal fun platformNotes(body: String, title: String): String {
    val lines = body.lines()
    val start = lines.indexOfFirst { it.trim() == "## $title" }
    if (start < 0) return body.trim()
    return lines.drop(start + 1).takeWhile { !it.trimStart().startsWith("## ") }.joinToString("\n").trim()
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
