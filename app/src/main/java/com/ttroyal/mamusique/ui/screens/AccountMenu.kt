package com.ttroyal.mamusique.ui.screens

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Groups
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.LinkOff
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.HeardStyles
import com.ttroyal.mamusique.discord.DiscordStatus
import com.ttroyal.mamusique.player.AudioQuality
import com.ttroyal.mamusique.player.PlaybackSettings
import com.ttroyal.mamusique.player.PlaybackStatus
import com.ttroyal.mamusique.playlists.PlaylistColors
import com.ttroyal.mamusique.profile.Profile
import com.ttroyal.mamusique.profile.ProfileFace
import com.ttroyal.mamusique.reco.SharedSettings
import com.ttroyal.mamusique.reco.StyleCuts
import com.ttroyal.mamusique.ui.components.QuotaBadge
import com.ttroyal.mamusique.ui.components.QuotaDisplay
import com.ttroyal.mamusique.ui.components.quotaSummary
import com.ttroyal.mamusique.ui.components.LocalDock
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.update.UpdateChannel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Menu de l'avatar et réglages. Mêmes rubriques et mêmes textes que account.js (web) et account.rs (PC).

private val MODES = listOf(PlaybackSettings.DJ, PlaybackSettings.FADE, PlaybackSettings.OFF)
private val ABOUT = mapOf(
    PlaybackSettings.DJ to "Scratch, montée, écho… calés sur la musique.",
    PlaybackSettings.FADE to "Le titre baisse pendant que le suivant monte.",
    PlaybackSettings.OFF to "Un titre finit, le suivant commence.",
)

@Composable
private fun Transitions(explain: Boolean) {
    val context: Context = LocalContext.current
    val received by SharedSettings.received.collectAsState()
    var changes by remember { mutableStateOf(0) }
    val mode = remember(received, changes) { PlaybackSettings.transition(context) }
    val secs = remember(received, changes) { PlaybackSettings.durationSec(context) }
    TransitionPicker(
        labels = MODES.map { PlaybackSettings.LABELS.getValue(it) },
        selected = MODES.indexOf(mode),
        about = if (explain) ABOUT[mode] else null,
        secs = secs.takeIf { mode != PlaybackSettings.OFF },
        range = PlaybackSettings.DURATION_RANGE,
        onSelect = { PlaybackSettings.setTransition(MODES[it]); changes++ },
        onSecs = { PlaybackSettings.setDurationSec(it); changes++ },
    )
}

/** Part de découvertes dans les mix et la suite automatique. */
@Composable
private fun Discovery() {
    val received by SharedSettings.received.collectAsState()
    var changes by remember { mutableStateOf(0) }
    val percent = remember(received, changes) { SharedSettings.discoveryPercent }
    SettingSlider("Découvertes", "Part de découvertes en pour cent", percent, 0..100, 5, "%") { SharedSettings.setDiscoveryPercent(it); changes++ }
    Text(
        "Part de titres jamais écoutés. Les mix déjà prêts ne changent pas.",
        color = AppColors.TextMuted, fontSize = 13.sp, lineHeight = 19.sp,
    )
}

/** Pause des recommandations, à portée de main dans le menu et dans les réglages. */
@Composable
private fun RecoPause() {
    val received by SharedSettings.received.collectAsState()
    var changes by remember { mutableStateOf(0) }
    val on = remember(received, changes) { SharedSettings.recoPaused }
    SwitchRow("Pause des recommandations", "Rien n'est noté jusqu'à 5 h", on) { SharedSettings.setRecoPaused(it); changes++ }
}

/** Couper des styles : l'interrupteur, puis le choix des styles quand il est mis. */
@Composable
private fun StyleCut() {
    val received by SharedSettings.received.collectAsState()
    var changes by remember { mutableStateOf(0) }
    var every by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { HeardStyles.ask(MaMusiqueApp.instance.server); changes++ }
    val on = remember(received, changes) { SharedSettings.stylesCut }
    val picked = remember(received, changes) { SharedSettings.mutedStyles }
    val all = remember(changes) { HeardStyles.all() }
    val note = if (picked.isEmpty()) "Leurs titres sont sautés jusqu'à 5 h" else "${picked.joinToString(", ")} · jusqu'à 5 h"
    SwitchRow("Couper des styles", note, on) { SharedSettings.setStylesCut(it); changes++ }
    if (!on) return
    val list = StyleCuts.offer(all, every, picked, 8)
    if (list.isEmpty()) Text("La liste des styles arrive dès que tu es en ligne.", color = AppColors.TextMuted, fontSize = 13.sp)
    StyleChips(list, picked, onMore = if (list.size < all.size) ({ every = true }) else null) { StyleCuts.toggle(it); changes++ }
}

/** La pastille du compte, en haut de l'accueil et de la page de panne : ouvre le menu. */
@Composable
fun ProfileButton(onSettings: () -> Unit, onLogout: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    if (menu) AccountSheet(onClose = { menu = false }, onSettings = onSettings, onLogout = onLogout)
    Box {
        ProfileFace(40.dp) { menu = true }
        QuotaBadge(Modifier.matchParentSize())
    }
}

/** Le menu de l'avatar, en bas de l'écran. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AccountSheet(onClose: () -> Unit, onSettings: () -> Unit, onLogout: () -> Unit) {
    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = AppColors.Surface,
        dragHandle = { Box(Modifier.padding(top = 10.dp, bottom = 16.dp).size(36.dp, 4.dp).background(AppColors.ProgressTrack, RoundedCornerShape(2.dp))) },
    ) {
        Column(Modifier.verticalScroll(rememberScrollState()).navigationBarsPadding().padding(start = 12.dp, end = 12.dp, bottom = 16.dp)) {
            Row(Modifier.fillMaxWidth().padding(start = 8.dp, bottom = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                AccountName(Profile.name.ifEmpty { "Ton compte" }, { ProfileFace(48.dp) }) { onClose(); onSettings() }
                IconButton(onClick = onClose) { Icon(Icons.Filled.Close, "Fermer", tint = AppColors.Text) }
            }
            Column(Modifier.fillMaxWidth().background(AppColors.SurfaceAlt, RoundedCornerShape(20.dp)).padding(16.dp)) {
                Text("Transitions", fontSize = 15.sp, fontWeight = FontWeight.Bold, modifier = Modifier.padding(bottom = 14.dp))
                Transitions(explain = false)
            }
            Column(Modifier.padding(top = 10.dp)) {
                Box(Modifier.padding(horizontal = 12.dp)) { RecoPause() }
                Column(Modifier.padding(horizontal = 12.dp)) { StyleCut() }
                MenuRow(Icons.Filled.Groups, "Soirée", more = true) { onClose(); MaMusiqueApp.instance.party.screen.value = true }
                MenuRow(Icons.Filled.Tune, "Réglages", more = true) { onClose(); onSettings() }
                MenuRow(Icons.AutoMirrored.Filled.Logout, "Se déconnecter") { onClose(); onLogout() }
            }
        }
    }
}

/** Les réglages, sur une page entière. */
@Composable
fun SettingsScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    Column(
        Modifier.fillMaxSize().background(AppColors.Bg).verticalScroll(rememberScrollState()).statusBarsPadding()
            .padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = LocalDock.current + 24.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = AppColors.Text) }
            Text("Réglages", fontSize = 22.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.padding(start = 4.dp))
        }
        SettingsGroup("Profil") { ProfileSettings(context) }
        SettingsGroup("Affichage") {
            SwitchRow("Qualité audio", "Opus · 48 kHz · 140 kb/s", AudioQuality.shown) { AudioQuality.show(it) }
            SwitchRow("Style des titres", "Sur les pochettes et dans les listes", StyleCuts.shown) { StyleCuts.show(it) }
            SwitchRow("Podcasts sur l’accueil", "Les tiens, puis les plus écoutés en France", SharedSettings.flag(SharedSettings.HOME_PODCASTS)) {
                SharedSettings.setFlag(SharedSettings.HOME_PODCASTS, it)
            }
            if (QuotaDisplay.available) SwitchRow("Compteur de requêtes", quotaSummary(), QuotaDisplay.shown) { QuotaDisplay.set(it) }
            if (DiscordStatus.available) {
                val problem by DiscordStatus.problem.collectAsState()
                val shown by DiscordStatus.shown.collectAsState()
                val on = DiscordStatus.enabled
                val account by DiscordStatus.account.collectAsState()
                val away by MaMusiqueApp.instance.devices.shown.collectAsState()
                val playing by PlaybackStatus.playing.collectAsState()
                val state = when {
                    !on -> null
                    away?.playing == true -> "La musique sort de : ${away?.name}"
                    problem != null -> problem
                    shown && account == DiscordStatus.Account.LINKED -> "Envoyé avec ton compte Discord"
                    shown -> "Relie ton compte Discord pour l'afficher"
                    playing -> "Connexion à Discord…"
                    else -> null
                }
                SwitchRow("Statut Discord", state ?: "Ce que tu écoutes, même PC éteint", on) { SharedSettings.setFlag(SharedSettings.DISCORD, it) }
                if (on) {
                    val linked = account == DiscordStatus.Account.LINKED
                    MenuRow(
                        if (linked) Icons.Filled.LinkOff else Icons.Filled.Link,
                        when (account) {
                            DiscordStatus.Account.NONE -> "Relier mon compte Discord"
                            DiscordStatus.Account.WAITING -> "En attente de Discord… (réessayer)"
                            DiscordStatus.Account.LINKED -> "Délier mon compte Discord"
                        },
                    ) { if (linked) DiscordStatus.unlink(context) else DiscordStatus.link(context) }
                }
                if (on && DiscordStatus.testing) {
                    MenuRow(Icons.Filled.ContentCopy, "Copier le journal Discord") {
                        DiscordStatus.report(context) { text ->
                            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Journal Discord", text))
                            Toast.makeText(context, "Journal copié", Toast.LENGTH_SHORT).show()
                        }
                    }
                }
            }
        }
        SettingsGroup("Transitions") { Transitions(explain = true) }
        SettingsGroup("Styles") {
            StyleCut()
            Text(
                "Un titre que tu lances toi-même passe quand même. Tout revient seul à 5 h du matin.",
                color = AppColors.TextMuted, fontSize = 13.sp, lineHeight = 19.sp,
            )
        }
        SettingsGroup("Recommandations") {
            Discovery()
            RecoPause()
            Text(
                "Rien n'entre dans « Récemment écoutés » ni dans ton bilan. Tout reprend seul à 5 h du matin.",
                color = AppColors.TextMuted, fontSize = 13.sp, lineHeight = 19.sp,
            )
        }
        SettingsGroup("Claude") { ClaudeSettings() }
        SettingsGroup("Mises à jour") { Updates(context) }
    }
}

/** Pseudo, photo et couleur propres à MaMusique ; enregistrés dès qu'on les change. */
@Composable
private fun ProfileSettings(context: Context) {
    val scope = rememberCoroutineScope()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) scope.launch {
            try {
                Profile.setPhoto(withContext(Dispatchers.IO) { Profile.prepare(context.contentResolver, uri) })
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Toast.makeText(context, "Cette image ne peut pas être lue.", Toast.LENGTH_LONG).show()
            }
        }
    }
    val colors = listOf("Bleu clair" to null) + PlaylistColors.ALL
    ProfileForm(
        face = { ProfileFace(72.dp) },
        name = Profile.chosenName,
        hint = Profile.account?.name.orEmpty().ifBlank { "Ton pseudo" },
        hasPhoto = Profile.photo.isNotEmpty(),
        colors = colors.map { (name, c) -> name to c?.let { Color(it) } },
        selected = colors.indexOfFirst { it.second == Profile.color },
        onName = Profile::rename,
        onPhoto = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
        onRemove = Profile::removePhoto,
        onColor = { Profile.recolor(colors[it].second) },
    )
}

@Composable
private fun Updates(context: Context) {
    val updater = MaMusiqueApp.instance.updater
    val channel by updater.channel.collectAsState()
    val status by updater.status.collectAsState()
    val ready by updater.ready.collectAsState()
    val installed by updater.installedNotes.collectAsState()
    val version = "Version ${updater.currentBuild}"
    val offer = ready?.first
    val busy = status.startsWith("Recherche") || status.startsWith("Téléchargement du")
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        UpdateRow(
            title = if (offer != null) "Version ${offer.build} prête" else status.substringBefore(" : "),
            note = if (offer != null) "Touche Installer dans le bandeau" else status.substringAfter(" : ", version),
            ok = status == "À jour",
            icon = if (offer != null) Icons.Filled.Download else Icons.Filled.Sync,
            onCheck = if (busy) null else ({ updater.checkNow() }),
        )
        val channels = listOf(UpdateChannel.PROD, UpdateChannel.DEV)
        ChoiceCards(listOf(UpdateChannel.PROD.label to "Stable, déjà testée", UpdateChannel.DEV.label to "Nouveautés en avance"), channels.indexOf(channel)) {
            if (channels[it] != channel) {
                updater.setChannel(channels[it])
                Toast.makeText(
                    context,
                    if (channels[it] == UpdateChannel.DEV) "Bêta : dernières nouveautés, parfois instables" else "Prod : la prochaine version stable s'installera",
                    Toast.LENGTH_LONG,
                ).show()
            }
        }
        // Les nouveautés de la mise à jour trouvée, sinon celles de la version installée.
        val notes = offer?.notes ?: installed
        var open by rememberSaveable { mutableStateOf(false) }
        if (notes.isNotEmpty()) NewsFold("Nouveautés de la version ${offer?.build ?: updater.currentBuild}", notes, open) { open = !open }
    }
}
