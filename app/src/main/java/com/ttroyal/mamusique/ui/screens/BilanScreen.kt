package com.ttroyal.mamusique.ui.screens

import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.FileDownload
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.reco.trackFrom
import com.ttroyal.mamusique.profile.Profile
import com.ttroyal.mamusique.ui.components.ErrorView
import com.ttroyal.mamusique.ui.components.LocalOpenArtist
import com.ttroyal.mamusique.ui.components.rememberLoad
import com.ttroyal.mamusique.ui.components.LocalDock
import com.ttroyal.mamusique.ui.theme.AppColors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.time.LocalDate
import java.time.ZoneId

/** Bilan d'écoute, calculé par le serveur ; le dernier résultat de chaque période est gardé pour l'ouvrir hors ligne. */
object Bilan {
    /** Récap ouvert en plein écran, par-dessus toute l'app. */
    val recap = MutableStateFlow<JSONObject?>(null)

    private var myName: String? = null
    private val app get() = MaMusiqueApp.instance
    private val kept get() = File(app.filesDir, "bilan")
    private val images get() = File(app.cacheDir, "bilan")

    private suspend fun name(): String = Profile.chosenName.ifEmpty { null } ?: myName ?: runCatching { app.api.me().name }.getOrNull().orEmpty().also { if (it.isNotEmpty()) myName = it }

    private fun path(end: String, vararg params: Pair<String, String>) = "/v1/bilan$end?" +
        (listOf("tz" to ZoneId.systemDefault().id) + params).joinToString("&") { (k, v) -> "$k=${Uri.encode(v)}" }

    suspend fun read(period: String): JSONObject {
        val file = File(kept, "$period.json")
        try {
            val d = app.server.call("GET", path("", "period" to period, "name" to name()))
            withContext(Dispatchers.IO) { runCatching { kept.mkdirs(); file.writeText(d.toString()) } }
            return d
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            return withContext(Dispatchers.IO) { runCatching { JSONObject(file.readText()) }.getOrNull() }
                ?: throw IOException("Ton bilan n’a pas pu se charger. Vérifie ta connexion.")
        }
    }

    /** Ce que l'accueil annonce, ou null. */
    suspend fun announced(): JSONObject? = app.server.call("GET", path("/home")).takeIf { it.optJSONArray("print") != null }

    /** La carte à partager, en PNG dans le cache ; relue à chaque ouverture, car le mois avance. */
    suspend fun card(period: String, square: Boolean): File {
        val bytes = app.server.image(path("/card", "period" to period, "format" to if (square) "square" else "story", "name" to name()))
        return withContext(Dispatchers.IO) {
            images.mkdirs()
            File(images, "mamusique-$period${if (square) "-carre" else ""}.png").apply { writeBytes(bytes) }
        }
    }

    /** À la déconnexion. */
    fun forget() {
        myName = null
        recap.value = null
        kept.deleteRecursively()
        images.deleteRecursively()
    }
}

private class Card(val file: File, val image: ImageBitmap)

/** La carte d'une période : null pendant l'attente, un échec si elle n'a pas pu se charger. */
@Composable
private fun rememberCard(period: String, square: Boolean): Result<Card>? = key(period, square) {
    produceState<Result<Card>?>(null) {
        value = try {
            val f = Bilan.card(period, square)
            val image = withContext(Dispatchers.IO) { BitmapFactory.decodeFile(f.path)?.asImageBitmap() } ?: throw IOException("Image illisible")
            Result.success(Card(f, image))
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            Result.failure(e)
        }
    }.value
}

@Composable
fun BilanScreen(first: String, player: PlayerConnection, onBack: () -> Unit, onMix: () -> Unit) {
    // Périodes visitées : « retour » revient à la précédente avant de fermer la page.
    val visited = remember { mutableStateListOf(first.ifEmpty { LocalDate.now().toString().take(7) }) }
    val period = visited.last()
    val back: () -> Unit = { if (visited.size > 1) visited.removeAt(visited.lastIndex) else onBack() }
    BackHandler(visited.size > 1, back)
    val go: (String) -> Unit = { p ->
        val seen = visited.indexOf(p)
        if (seen >= 0) while (visited.size > seen + 1) visited.removeAt(visited.lastIndex) else visited.add(p)
    }
    val load = rememberLoad("bilan:$period:${Profile.chosenName}") { Bilan.read(period) }
    val state by player.state.collectAsState()
    val openArtist = LocalOpenArtist.current
    var sharing by remember { mutableStateOf(false) }
    val d = load.data

    key(period) {
        Column(Modifier.fillMaxSize().statusBarsPadding().verticalScroll(rememberScrollState()).padding(bottom = LocalDock.current), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.widthIn(max = 640.dp)) {
                BilanTop(d, back, go)
                when {
                    d != null -> {
                        val sound = d.optJSONObject("soundtrack")
                        val source = sound?.optString("name")
                        fun play(list: List<JSONObject>, at: Int, chosen: Boolean) = player.playQueue(list.map(::trackFrom), at, source = source, chosen = chosen)
                        BilanBody(
                            d, playing = state.isPlaying && player.isFrom(source), currentId = state.current?.id,
                            act = BilanActions(
                                go = go,
                                recap = { Bilan.recap.value = d },
                                share = { sharing = true },
                                soundtrack = { player.playOrToggle(source) { play(sound?.list("tracks").orEmpty(), 0, chosen = false) } },
                                title = { i -> play(d.list("titles").map { it.getJSONObject("track") }, i, chosen = true) },
                                artist = { name -> openArtist?.invoke(null, name, null) },
                                mix = onMix,
                            ),
                        )
                    }
                    load.error != null -> Box(Modifier.height(320.dp)) { ErrorView(load.error, load.reload) }
                    else -> Box(Modifier.fillMaxWidth().height(320.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = AppColors.Accent) }
                }
            }
        }
    }
    if (sharing) ShareSheet(period) { sharing = false }
}

/** Le récap par-dessus l'app (voir MainActivity). */
@Composable
fun RecapScreen(d: JSONObject, player: PlayerConnection) {
    val period = d.optString("period")
    val card = rememberCard(period, square = false)
    var sharing by remember { mutableStateOf(false) }
    RecapView(
        d, card?.getOrNull()?.image,
        onClose = { Bilan.recap.value = null },
        onShare = { sharing = true },
        onSoundtrack = {
            val sound = d.optJSONObject("soundtrack")
            player.playQueue(sound?.list("tracks").orEmpty().map(::trackFrom), 0, source = sound?.optString("name"))
            Bilan.recap.value = null
        },
    )
    if (sharing) ShareSheet(period) { sharing = false }
}

/* ---------- Partage ---------- */

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ShareSheet(period: String, onClose: () -> Unit) {
    var format by remember { mutableIntStateOf(0) }
    val card = rememberCard(period, square = format == 1)
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    fun toast(text: String) = Toast.makeText(context, text, Toast.LENGTH_SHORT).show()
    fun use(action: suspend (File) -> Unit) {
        val file = card?.getOrNull()?.file ?: return
        scope.launch {
            try {
                action(file)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                toast("Impossible de partager l’image")
            }
        }
    }
    ModalBottomSheet(onDismissRequest = onClose, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = AppColors.Surface) {
        Column(Modifier.padding(horizontal = 18.dp)) {
            Text("Partager", fontSize = 20.sp, fontWeight = FontWeight.ExtraBold)
            Spacer(Modifier.height(12.dp))
            Box(Modifier.fillMaxWidth().height(400.dp), contentAlignment = Alignment.Center) {
                when {
                    card == null -> CircularProgressIndicator(color = AppColors.Accent)
                    card.isFailure -> Text("L’image n’a pas pu se charger.", fontSize = 14.sp, color = AppColors.TextMuted)
                    else -> card.getOrNull()?.image?.let { CardImage(it) }
                }
            }
            BilanSegments(listOf("Story", "Carré"), format, Modifier.padding(vertical = 18.dp).fillMaxWidth(), stretch = true) { format = it }
            Row(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
                // Avant Android 10, écrire dans la galerie demande une permission : « Envoyer » suffit.
                if (Build.VERSION.SDK_INT >= 29) Way(Icons.Filled.FileDownload, "Enregistrer", Modifier.weight(1f)) {
                    use { withContext(Dispatchers.IO) { saveToGallery(context, it) }; toast("Image enregistrée") }
                }
                Way(Icons.Filled.ContentCopy, "Copier", Modifier.weight(1f)) {
                    use {
                        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newUri(context.contentResolver, "MaMusique", shared(context, it)))
                        if (Build.VERSION.SDK_INT < 33) toast("Image copiée") // ensuite, Android le montre lui-même
                    }
                }
                Way(Icons.Filled.Share, "Envoyer", Modifier.weight(1f)) {
                    use {
                        val uri = shared(context, it)
                        val send = Intent(Intent.ACTION_SEND).setType("image/png").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        send.clipData = ClipData.newRawUri(null, uri) // l'aperçu du menu de partage
                        context.startActivity(Intent.createChooser(send, null))
                    }
                }
            }
        }
    }
}

@Composable
private fun CardImage(image: ImageBitmap) = Image(
    image, "Ta carte à partager", contentScale = ContentScale.Fit,
    modifier = (if (image.height > image.width) Modifier.size(400.dp * image.width / image.height, 400.dp) else Modifier.size(320.dp)).clip(RoundedCornerShape(22.dp)),
)

@Composable
private fun Way(icon: ImageVector, label: String, modifier: Modifier, onClick: () -> Unit) {
    Column(
        modifier.clip(RoundedCornerShape(20.dp)).clickable(role = Role.Button, onClick = onClick).padding(vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.size(56.dp).clip(RoundedCornerShape(20.dp)).background(AppColors.SurfaceAlt), contentAlignment = Alignment.Center) {
            Icon(icon, null, tint = AppColors.Text, modifier = Modifier.size(24.dp))
        }
        Text(label, fontSize = 13.sp, fontWeight = FontWeight.Bold)
    }
}

private fun shared(context: Context, file: File): Uri = FileProvider.getUriForFile(context, "${context.packageName}.share", file)

private fun saveToGallery(context: Context, file: File) {
    val values = ContentValues().apply {
        put(MediaStore.Images.Media.DISPLAY_NAME, file.name)
        put(MediaStore.Images.Media.MIME_TYPE, "image/png")
        if (Build.VERSION.SDK_INT >= 29) put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/MaMusique")
    }
    val to = context.contentResolver
    val uri = to.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: throw IOException("Galerie indisponible")
    try {
        (to.openOutputStream(uri) ?: throw IOException("Galerie indisponible")).use { out -> file.inputStream().use { it.copyTo(out) } }
    } catch (e: IOException) {
        to.delete(uri, null, null) // pas d'image vide dans la galerie
        throw e
    }
}
