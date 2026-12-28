package com.ttroyal.mamusique.discord

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import androidx.media3.common.C
import androidx.media3.common.Player
import com.ttroyal.mamusique.BuildConfig
import com.ttroyal.mamusique.api.Track
import com.ttroyal.mamusique.auth.SecurePrefs
import com.ttroyal.mamusique.auth.Tokens
import com.ttroyal.mamusique.onair.isOnAir
import com.ttroyal.mamusique.onair.isRadio
import com.ttroyal.mamusique.player.toTrack
import com.ttroyal.mamusique.reco.SharedSettings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import java.lang.ref.WeakReference
import kotlin.math.abs

/** Le kit de Discord, à travers cpp/discord.c. Toujours appelé depuis le même fil. */
internal object Kit {
    /** Rappelé, il repart d'une connexion neuve. */
    external fun start(app: Long)
    external fun show(texts: Array<ByteArray?>, start: Long, end: Long, simple: Boolean)
    external fun log(): ByteArray?
    external fun clear()
    external fun pump(): Int
    external fun error(): String

    /** Compte Discord : demande d'accord, renouvellement, connexion, retrait. La réponse arrive par [link]. */
    external fun authorize()
    external fun refresh(token: ByteArray)
    external fun login(token: ByteArray)
    external fun revoke(token: ByteArray)
    external fun disconnect()
    external fun status(): Int
    external fun link(): Int
    external fun tokens(): String
}

/** Ce qui s'affiche sur le profil. Mêmes règles que pc/src/discord.rs. */
internal data class Shown(val track: Track, /** Début et fin (ms depuis 1970) ; pas de fin pour une radio : 0. */ val start: Long, val end: Long) {
    /** Rien à changer sur le profil. */
    fun same(o: Shown) = track == o.track && abs(start - o.start) < DRIFT_MS && abs(end - o.end) < DRIFT_MS

    /** Dans l'ordre attendu par cpp/discord.c. */
    fun texts(): Array<ByteArray?> {
        val cover = track.thumbnail?.takeIf { it.startsWith("https://") && it.length <= MAX_URL }
        return listOf(text(track.title), text(track.artist), cover, text(track.album), LOGO, listenUrl(), PROJECT)
            .map { it?.toByteArray() }.toTypedArray()
    }

    /** Le morceau sur YouTube, pour l'écouter sans compte SB'Music. Rien pour une radio ou un podcast. */
    private fun listenUrl(): String? {
        if (track.isOnAir || track.title.isBlank()) return null
        return ("https://www.youtube.com/results?search_query=" + Uri.encode("${track.artist} ${track.title}".trim())).takeIf { it.length <= MAX_BUTTON_URL }
    }

    companion object {
        /** Au-delà de cet écart, on a bougé dans le titre : la barre de temps est à refaire. */
        private const val DRIFT_MS = 3_000L
        private const val MAX_TEXT = 128
        private const val MAX_URL = 256
        private const val MAX_BUTTON_URL = 512
        private const val PROJECT = "https://github.com/TTRoyal/MaMusique"
        private const val LOGO = "https://raw.githubusercontent.com/TTRoyal/MaMusique/main/pc/assets/icon.png"

        fun of(track: Track, positionMs: Long, durationMs: Long, now: Long): Shown {
            if (track.isRadio) return Shown(track, now, 0)
            val start = now - positionMs.coerceAtLeast(0)
            return Shown(track, start, if (durationMs > 1_000) start + durationMs else 0)
        }

        /** Discord refuse tout le statut si un texte fait moins de 2 ou plus de 128 caractères. */
        fun text(s: String?): String? {
            val t = s?.trim().orEmpty()
            val n = t.codePointCount(0, t.length)
            return when {
                n == 0 -> null
                n == 1 -> t + "\u200b"
                n > MAX_TEXT -> t.substring(0, t.offsetByCodePoints(0, MAX_TEXT - 1)) + "…"
                else -> t
            }
        }
    }
}

/**
 * Statut Discord : le titre joué sur ce téléphone s'affiche sur ton profil, PC éteint compris. On parle
 * à Discord par son kit, avec le compte relié dans les réglages, ou sinon par l'app Discord installée ici.
 * Le kit n'est pas dans le dépôt (voir web/README.md) : sans lui, [available] est faux et rien ne change.
 */
object DiscordStatus {
    /** Identifiant public de l'application, le même que dans pc/src/config.rs. */
    private const val APP_ID = 1585705735914922116L
    private const val DISCORD = "com.discord"

    /** Ce que l'app Discord ouvre aux autres apps, dans ses versions récentes. */
    private const val SERVICE = "com.discord.socialsdk.rpc.IDiscordRpcService"
    private const val TAG = "DiscordStatus"

    /** Discord ignore les changements trop rapprochés (environ 5 en 20 secondes). */
    private const val GAP_MS = 4_000L

    /** Renvoyé de temps en temps, pour revenir si Discord a redémarré entre-temps. */
    private const val REFRESH_MS = 15_000L

    /** Sans réponse après ce temps, Discord ne l'affiche pas. */
    private const val SILENCE_MS = 10_000L
    private const val PUMP_MS = 100L

    /** Réponses de Kit.link et état de Kit.status, voir cpp/discord.c. */
    private const val TOKENS = 2
    private const val FAILED = 3
    private const val LOGGED = 4
    private const val REFUSED = 5
    private const val READY = 3

    /** Accord demandé, plus attendu après ce temps. */
    private const val CONSENT_MS = 300_000L

    /** Entre deux essais de connexion du compte. */
    private const val LOGIN_GAP_MS = 20_000L

    /** Pareil quand le kit est déjà connecté, ou s'en occupe seul. */
    private const val SLOW_GAP_MS = 120_000L

    /** Le jeton dure 7 jours : renouvelé un jour avant. */
    private const val DAY_MS = 86_400_000L

    /** Laisse passer un trou entre deux titres, puis le temps d'effacer le statut. */
    private const val HOLE_MS = 1_500L
    private const val CLEAR_MS = 3_000L
    private const val LEAVE_MS = 1_000L

    val available get() = BuildConfig.DISCORD
    val enabled get() = SharedSettings.flag(SharedSettings.DISCORD)

    private val _shown = MutableStateFlow(false)

    /** Discord a accepté le titre joué ici : le PC n'a pas à l'afficher aussi (Devices). */
    val shown: StateFlow<Boolean> = _shown.asStateFlow()

    private val _problem = MutableStateFlow<String?>(null)

    /** Pourquoi rien ne s'affiche, pour les réglages. */
    val problem: StateFlow<String?> = _problem.asStateFlow()

    /** Essai, en Bêta seulement : la carte réduite au titre et à l'artiste. */
    val simple = MutableStateFlow(false)
    val testing get() = BuildConfig.UPDATE_CHANNEL == "dev"

    fun trySimple(on: Boolean) {
        simple.value = on
        if (loaded == true) handler.post { sent = null }
    }

    /** Ce qui ressemble à un jeton ou à un code ne quitte jamais le téléphone. */
    private val SECRET = Regex("(?=[\\w.~+/=-]*\\d)[\\w.~+/=-]{24,}|(?<=code=|token=|Bearer )[^\\s&\"]+")

    /** Ce que le kit a noté, à coller dans une conversation. [then] sur le fil principal. */
    fun report(context: Context, then: (String) -> Unit) {
        val discord = runCatching { context.packageManager.getPackageInfo(DISCORD, 0).versionName }.getOrNull()
        val head = "MaMusique ${BuildConfig.VERSION_CODE}, Discord $discord, Android ${Build.VERSION.SDK_INT}, compte ${account.value}, carte simple ${simple.value}, reçu ${shown.value}, ${problem.value ?: "pas de refus"}\n"
        val main = Handler(Looper.getMainLooper())
        if (loaded != true) then(head + "kit pas chargé")
        else handler.post { val text = head + Kit.log()?.toString(Charsets.UTF_8)?.replace(SECRET, "***"); main.post { then(text) } }
    }

    enum class Account { NONE, WAITING, LINKED }

    private val _account = MutableStateFlow(Account.NONE)

    /** Le compte Discord relié à ce téléphone. */
    val account: StateFlow<Account> = _account.asStateFlow()

    /** Relie le compte : l'app Discord s'ouvre et demande l'accord. Fil principal. */
    fun link(context: Context) {
        if (!ready(context.applicationContext)) return
        activity.get()?.let { runCatching { engine(it) } }
        _account.value = Account.WAITING
        _problem.value = null
        handler.post {
            step = Step.CONSENT
            askedAt = SystemClock.elapsedRealtime()
            Kit.authorize()
            startPump()
        }
    }

    fun unlink(context: Context) {
        if (!ready(context.applicationContext)) return
        handler.post {
            tokens?.let { Kit.revoke((it.refreshToken ?: it.accessToken).toByteArray()) }
            Kit.disconnect()
            forget()
            stopAt = SystemClock.elapsedRealtime() + CLEAR_MS
            startPump()
        }
    }

    private var activity = WeakReference<Activity>(null)
    private var loaded: Boolean? = null
    private val handler by lazy { Handler(HandlerThread("discord").apply { start() }.looper) }

    /** Le kit veut un écran de l'app pour démarrer. */
    fun screen(a: Activity) {
        if (!available) return
        activity = WeakReference(a)
        if (secure == null) {
            val store = SecurePrefs(a.applicationContext, "discord_account").also { secure = it }
            // La lecture déchiffre : pas sur le fil de l'écran.
            handler.post {
                tokens = store.getString("tokens")?.let { runCatching { Json.decodeFromString<Tokens>(it) }.getOrNull() }
                if (tokens != null) _account.value = Account.LINKED
            }
        }
    }

    private fun engine(screen: Activity) {
        // Par son nom : le kit manque dans les compilations locales.
        Class.forName("com.discord.socialsdk.DiscordSocialSdkInit").getMethod("setEngineActivity", Activity::class.java).invoke(null, screen)
    }

    /** Suit la lecture de ce téléphone. Fil principal. */
    fun follow(context: Context, player: Player, playing: StateFlow<Boolean>, scope: CoroutineScope) {
        if (!available) return
        val app = context.applicationContext
        // Écran éteint et musique en pause, le processeur s'endort : il faut d'abord effacer le statut.
        val wake = (app.getSystemService(Context.POWER_SERVICE) as PowerManager)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "MaMusique:discord").apply { setReferenceCounted(false) }
        scope.launch {
            try {
                playing.collectLatest { on ->
                    if (on) {
                        while (true) {
                            tick(app, player)
                            delay(1_000)
                        }
                    } else {
                        wake.acquire(HOLE_MS + CLEAR_MS)
                        delay(HOLE_MS)
                        want(null)
                        awaitCancellation()
                    }
                }
            } finally {
                wake.acquire(CLEAR_MS)
                want(null)
            }
        }
    }

    private fun tick(app: Context, player: Player) {
        val item = player.currentMediaItem
        if (!enabled || item == null || !ready(app)) return want(null)
        val track = item.toTrack()
        val duration = player.duration.takeIf { it != C.TIME_UNSET } ?: ((track.duration ?: 0.0) * 1000).toLong()
        want(Shown.of(track, player.currentPosition, duration, System.currentTimeMillis()))
    }

    /** Charge le kit la première fois qu'un titre joue : inutile avant, et il est gros. */
    private fun ready(app: Context): Boolean {
        loaded?.let { return it }
        if (!installed(app)) {
            _problem.value = "L'app Discord n'est pas installée ici"
            return false
        }
        if (app.packageManager.queryIntentServices(Intent(SERVICE).setPackage(DISCORD), 0).isEmpty()) {
            _problem.value = "L'app Discord est trop ancienne : mets-la à jour"
            return false
        }
        val screen = activity.get() ?: run {
            // Lancé par la voiture ou un casque : à la prochaine ouverture.
            _problem.value = "Ferme puis rouvre MaMusique"
            return false
        }
        prefs = app.getSharedPreferences("discord", Context.MODE_PRIVATE)
        val ok = attempt() && try {
            engine(screen)
            System.loadLibrary("discord_partner_sdk")
            System.loadLibrary("mamusique_discord")
            true
        } catch (e: Exception) {
            Log.w(TAG, "kit refusé", e)
            false
        } catch (e: LinkageError) {
            Log.w(TAG, "kit absent pour ce téléphone", e)
            false
        }
        if (ok) {
            _problem.value = null
            handler.post(::connect)
        } else {
            _problem.value = "Indisponible sur ce téléphone"
        }
        loaded = ok
        return ok
    }

    private lateinit var prefs: SharedPreferences

    /** Un kit qui ferait planter l'app deux fois de suite est laissé de côté jusqu'à la version suivante. */
    @SuppressLint("ApplySharedPref") // écrit avant un plantage éventuel
    private fun attempt(): Boolean {
        val tries = if (prefs.getInt("version", 0) == BuildConfig.VERSION_CODE) prefs.getInt("tries", 0) else 0
        if (tries >= 2) return false
        prefs.edit().putInt("version", BuildConfig.VERSION_CODE).putInt("tries", tries + 1).commit()
        return true
    }

    private fun installed(app: Context) = runCatching { app.packageManager.getPackageInfo(DISCORD, 0) }.isSuccess

    /* ---------- Sur le fil du kit ---------- */

    private var wanted: Shown? = null
    private var sent: Shown? = null
    private var sentAt = 0L
    private var stopAt = 0L
    private var running = false
    private var left = false

    /** Le dernier envoi a échoué : le suivant repart d'une connexion neuve. */
    private var broken = false
    private val survived = Runnable { prefs.edit().putInt("tries", 0).apply() }

    private fun connect() {
        Kit.start(APP_ID)
        broken = false
        step = Step.IDLE
        askedAt = 0
        handler.removeCallbacks(survived)
        handler.postDelayed(survived, 10_000)
    }

    private fun want(s: Shown?) {
        if (loaded != true) return
        handler.post {
            // Radio : on compte depuis le début de l'écoute, même quand le titre à l'antenne change.
            val before = wanted
            wanted = if (s != null && s.track.isRadio && before?.track?.id == s.track.id) s.copy(start = before.start) else s
            if (s == null && before != null) {
                Kit.clear()
                sent = null
                _shown.value = false
                _problem.value = null
                stopAt = SystemClock.elapsedRealtime() + CLEAR_MS
            }
            if (wanted != null) startPump()
        }
    }

    private fun startPump() {
        if (running) return
        running = true
        handler.post(pump)
    }

    /* ---------- Compte relié, sur le même fil ---------- */

    private enum class Step { IDLE, CONSENT, REFRESH, LOGIN }

    private var step = Step.IDLE
    private var askedAt = 0L
    private var secure: SecurePrefs? = null
    private var tokens: Tokens? = null

    private fun save(t: Tokens?) {
        tokens = t
        secure?.putString("tokens", t?.let { Json.encodeToString(Tokens.serializer(), it) })
        _account.value = if (t == null) Account.NONE else Account.LINKED
    }

    private fun forget() {
        step = Step.IDLE
        askedAt = 0
        sent = null
        _shown.value = false
        save(null)
    }

    /** Suit la demande en cours. */
    private fun answered(now: Long) {
        when (Kit.link()) {
            TOKENS -> {
                val (access, refresh, seconds) = Kit.tokens().split("\n").takeIf { it.size == 3 } ?: return
                save(Tokens(access, refresh.ifEmpty { null }, System.currentTimeMillis() + (seconds.toLongOrNull() ?: 0) * 1000))
                step = Step.IDLE
                askedAt = 0 // connexion tout de suite
                _problem.value = null
                stopAt = now + CLEAR_MS
            }
            LOGGED -> step = Step.IDLE
            FAILED -> refused(false, Kit.error())
            REFUSED -> refused(true, Kit.error())
            else -> if (step == Step.CONSENT && now - askedAt > CONSENT_MS) refused(false, "pas de réponse")
        }
    }

    /** [final] : Discord a dit non, ce n'est pas une coupure de réseau. */
    private fun refused(final: Boolean, why: String) {
        val at = step
        step = Step.IDLE
        Log.w(TAG, "compte : $at, $why")
        when {
            at == Step.CONSENT -> {
                _account.value = if (tokens == null) Account.NONE else Account.LINKED
                _problem.value = "Compte Discord pas relié (${why.trim()})"
            }
            final && at == Step.REFRESH -> { forget(); _problem.value = "Relie de nouveau ton compte Discord" }
            // Jeton refusé avant l'heure : à renouveler au prochain essai.
            final && at == Step.LOGIN -> tokens = tokens?.copy(expiresAt = 0)
            else -> _problem.value = "Compte Discord injoignable (${why.trim()})"
        }
    }

    /** Le compte est connecté. Sinon, on s'en occupe. */
    private fun connected(now: Long, t: Tokens): Boolean {
        val status = Kit.status()
        val ready = status == READY
        val old = t.expiresAt - System.currentTimeMillis() < DAY_MS
        val free = step == Step.IDLE && (askedAt == 0L || now - askedAt > if (status == 0) LOGIN_GAP_MS else SLOW_GAP_MS)
        if (free && (!ready || old)) {
            askedAt = now
            val refresh = t.refreshToken
            if (old && refresh != null) {
                step = Step.REFRESH
                Kit.refresh(refresh.toByteArray())
            } else {
                step = Step.LOGIN
                Kit.login(t.accessToken.toByteArray())
            }
        }
        return ready
    }

    private val pump = object : Runnable {
        override fun run() {
            val now = SystemClock.elapsedRealtime()
            val answer = Kit.pump()
            answered(now)
            val w = wanted
            val t = tokens
            if (w == null) {
                // En pause, le compte ne reste pas connecté.
                if (step == Step.IDLE && t != null && now >= stopAt - LEAVE_MS && Kit.status() != 0 && !left) { left = true; Kit.disconnect() }
                if (step != Step.CONSENT && now >= stopAt) { running = false; left = false; askedAt = 0; step = Step.IDLE; return }
            } else if (step == Step.CONSENT || (t != null && !connected(now, t))) {
                // À renvoyer une fois le compte connecté.
                left = false
                sent = null
                _shown.value = false
            } else {
                left = false
                when {
                    sent != null && answer == 1 -> { _shown.value = true; _problem.value = null }
                    sent != null && answer == 2 -> failed(Kit.error())
                    sent != null && now - sentAt > SILENCE_MS -> failed("pas de réponse " + Kit.error())
                }
                val since = now - sentAt
                // Après un échec, sans se presser, même si le titre change.
                if (since >= REFRESH_MS || (!broken && since >= GAP_MS && sent?.same(w) != true)) {
                    if (broken && attempt()) connect()
                    val texts = w.texts()
                    if (simple.value) for (i in 2 until texts.size) texts[i] = null
                    Kit.show(texts, w.start, w.end, simple.value)
                    sent = w
                    sentAt = now
                }
            }
            handler.postDelayed(this, PUMP_MS)
        }
    }

    private fun failed(why: String) {
        broken = true
        val text = "Discord ne l'affiche pas (${why.trim()})"
        if (_problem.value != text) Log.w(TAG, text)
        _shown.value = false
        _problem.value = text
    }
}
