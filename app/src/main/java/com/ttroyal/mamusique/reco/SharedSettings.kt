package com.ttroyal.mamusique.reco

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.mutableStateMapOf
import com.ttroyal.mamusique.player.PlaybackSettings
import com.ttroyal.mamusique.profile.cleanProfileName
import com.ttroyal.mamusique.profile.isProfileColor
import com.ttroyal.mamusique.profile.isProfilePhoto
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import java.time.ZonedDateTime

/**
 * Réglages communs à tous les appareils, partagés par le journal (événement « setting », le plus
 * récent gagne). Mêmes noms et mêmes règles que pc/src/shared.rs et web/public/js/shared.js.
 */
object SharedSettings {
    const val TRANSITION = "transition"
    const val TRANSITION_SECS = "transition_secs"
    const val PARTY_CONTROL = "party_control"
    const val DISCOVERY = "discovery_share"
    const val RECO_PAUSE = "reco_pause_until"

    /** Styles choisis dans « Couper des styles », séparés par « | » et gardés pour la prochaine fois. */
    const val MUTED_STYLES = "muted_styles"

    /** Fin de la coupure de ces styles (ms), 0 quand il n'y en a pas. */
    const val STYLES_PAUSE = "styles_pause_until"

    const val AUDIO_QUALITY = "show_audio_quality"
    const val QUOTA = "show_quota"

    /** Montrer sur Discord ce que tu écoutes (voir discord/DiscordStatus.kt). */
    const val DISCORD = "discord_status"

    /** Montrer le style des titres, sur les pochettes et dans les listes (voir [StyleCuts]). */
    const val STYLE = "show_style"

    /** La rangée « Podcasts » de l'accueil, éteinte par défaut. */
    const val HOME_PODCASTS = "home_podcasts"

    /** Profil (voir Profile) : vide, c'est celui de SB'Music. */
    const val PROFILE_NAME = "profile_name"
    const val PROFILE_PHOTO = "profile_photo"
    const val PROFILE_COLOR = "profile_color"
    private val TEXTS = listOf(PROFILE_NAME, PROFILE_PHOTO, PROFILE_COLOR)
    private val texts = mutableStateMapOf<String, String>()

    /** Interrupteurs de l'écran Réglages, activés par défaut sauf [HOME_PODCASTS] ; lus par l'interface, donc suivis par Compose. */
    private val FLAGS = listOf(AUDIO_QUALITY, QUOTA, DISCORD, STYLE, HOME_PODCASTS)
    private val flags = mutableStateMapOf<String, Boolean>()

    private val MODES = mapOf("dj" to PlaybackSettings.DJ, "fade" to PlaybackSettings.FADE, "off" to PlaybackSettings.OFF)
    private lateinit var prefs: SharedPreferences

    private val _received = MutableStateFlow(0)

    /** Change quand un réglage arrive d'un autre appareil. */
    val received: StateFlow<Int> = _received.asStateFlow()

    fun init(context: Context) {
        prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
        // Le compteur de requêtes était rangé ailleurs avant d'être partagé.
        val home = context.getSharedPreferences("home", Context.MODE_PRIVATE)
        if (home.contains(QUOTA)) {
            if (!prefs.contains(QUOTA)) prefs.edit().putBoolean(QUOTA, home.getBoolean(QUOTA, true)).apply()
            home.edit().remove(QUOTA).apply()
        }
        for (id in FLAGS) if (prefs.contains(id)) flags[id] = prefs.getBoolean(id, true)
        for (id in TEXTS) prefs.getString(id, null)?.let { texts[id] = it }
    }

    val partyControl: Boolean get() = prefs.getBoolean("partyControl", true)

    /** Réglage changé ici : gardé, puis envoyé aux autres appareils. */
    fun setTransition(v: Int) {
        prefs.edit().putInt("transition", v).apply()
        EventLog.setting(TRANSITION, MODES.entries.first { it.value == v }.key)
    }

    fun setTransitionSecs(v: Int) {
        prefs.edit().putInt("transitionSec", v).apply()
        EventLog.setting(TRANSITION_SECS, v)
    }

    fun setPartyControl(on: Boolean) {
        prefs.edit().putBoolean("partyControl", on).apply()
        EventLog.setting(PARTY_CONTROL, on)
    }

    /** Part de découvertes dans les recommandations, en pour cent. */
    val discoveryPercent get() = prefs.getInt(DISCOVERY, (RecoConfig.DISCOVERY_SHARE * 100).toInt()).coerceIn(0, 100)
    val discoveryShare get() = discoveryPercent / 100.0

    fun setDiscoveryPercent(v: Int) {
        prefs.edit().putInt(DISCOVERY, v).apply()
        EventLog.setting(DISCOVERY, v)
    }

    /**
     * Pause des recommandations : ce que tu écoutes n'est pas noté, jusqu'au prochain 5 h du matin
     * (comme sur le serveur, une journée finit à 5 h). Elle s'enlève seule : oubliée, elle ferait
     * perdre des semaines d'écoutes. Mêmes règles que pc/src/reco/pause.rs et web/public/js/pause.js.
     */
    val recoPaused get() = prefs.getLong(RECO_PAUSE, 0) > System.currentTimeMillis()

    fun setRecoPaused(on: Boolean) {
        val until = if (on) resumeAt(ZonedDateTime.now()) else 0L
        prefs.edit().putLong(RECO_PAUSE, until).apply()
        EventLog.setting(RECO_PAUSE, until)
    }

    /** Les styles choisis sont-ils coupés en ce moment ? Jusqu'à 5 h aussi (voir [StyleCuts]). */
    val stylesCut get() = prefs.getLong(STYLES_PAUSE, 0) > System.currentTimeMillis()

    fun setStylesCut(on: Boolean) {
        val until = if (on) resumeAt(ZonedDateTime.now()) else 0L
        prefs.edit().putLong(STYLES_PAUSE, until).apply()
        EventLog.setting(STYLES_PAUSE, until)
    }

    val mutedStyles get() = prefs.getString(MUTED_STYLES, null).orEmpty().split('|').filter { it.isNotEmpty() }

    fun setMutedStyles(list: List<String>) {
        val styles = list.joinToString("|")
        prefs.edit().putString(MUTED_STYLES, styles).apply()
        EventLog.setting(MUTED_STYLES, styles)
    }

    internal fun resumeAt(now: ZonedDateTime): Long =
        now.toLocalDate().plusDays(if (now.hour >= 5) 1 else 0).atTime(5, 0).atZone(now.zone).toInstant().toEpochMilli()

    fun flag(id: String): Boolean = flags[id] ?: (id != HOME_PODCASTS)

    fun setFlag(id: String, on: Boolean) {
        keep(id, on)
        EventLog.setting(id, on)
    }

    private fun keep(id: String, on: Boolean) {
        flags[id] = on
        prefs.edit().putBoolean(id, on).apply()
    }

    fun text(id: String): String = texts[id].orEmpty()

    fun setText(id: String, value: String) {
        keepText(id, value)
        EventLog.setting(id, value)
    }

    private fun keepText(id: String, value: String) {
        texts[id] = value
        prefs.edit().putString(id, value).apply()
    }

    /** Ceux qui ont été choisis sur ce téléphone. */
    fun chosen(): Map<String, Any> = buildMap {
        if (prefs.contains("transition")) MODES.entries.find { it.value == prefs.getInt("transition", 0) }?.let { put(TRANSITION, it.key) }
        if (prefs.contains("transitionSec")) put(TRANSITION_SECS, prefs.getInt("transitionSec", 0))
        if (prefs.contains("partyControl")) put(PARTY_CONTROL, partyControl)
        if (prefs.contains(DISCOVERY)) put(DISCOVERY, discoveryPercent)
        if (prefs.contains(RECO_PAUSE)) put(RECO_PAUSE, prefs.getLong(RECO_PAUSE, 0))
        if (prefs.contains(STYLES_PAUSE)) put(STYLES_PAUSE, prefs.getLong(STYLES_PAUSE, 0))
        prefs.getString(MUTED_STYLES, null)?.let { put(MUTED_STYLES, it) }
        for (id in FLAGS) if (prefs.contains(id)) put(id, prefs.getBoolean(id, true))
        for (id in TEXTS) prefs.getString(id, null)?.let { put(id, it) }
    }

    /** Réglage changé sur un autre appareil. */
    fun receive(id: String, value: Any?) {
        if (id in FLAGS) return keep(id, value as? Boolean ?: return)
        if (id in TEXTS) {
            val s = value as? String ?: return
            when (id) {
                PROFILE_NAME -> keepText(id, cleanProfileName(s))
                PROFILE_PHOTO -> if (isProfilePhoto(s)) keepText(id, s)
                PROFILE_COLOR -> if (isProfileColor(s)) keepText(id, s)
            }
            return
        }
        val e = prefs.edit()
        when (id) {
            TRANSITION -> e.putInt("transition", MODES[value] ?: return)
            TRANSITION_SECS -> e.putInt("transitionSec", Math.round((value as? Number ?: return).toFloat()).coerceIn(PlaybackSettings.DURATION_RANGE))
            DISCOVERY -> e.putInt(DISCOVERY, Math.round((value as? Number ?: return).toFloat()).coerceIn(0, 100))
            MUTED_STYLES -> e.putString(MUTED_STYLES, (value as? String)?.takeIf { it.length <= 2000 } ?: return)
            RECO_PAUSE, STYLES_PAUSE -> e.putLong(id, (value as? Number)?.toLong()?.takeIf { it >= 0 } ?: return)
            PARTY_CONTROL -> e.putBoolean("partyControl", value as? Boolean ?: return)
            else -> return
        }
        e.apply()
        _received.update { it + 1 }
    }
}
