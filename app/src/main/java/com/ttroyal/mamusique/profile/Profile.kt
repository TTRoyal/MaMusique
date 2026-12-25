package com.ttroyal.mamusique.profile

import android.content.ContentResolver
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import com.ttroyal.mamusique.api.User
import com.ttroyal.mamusique.playlists.PlaylistColors
import com.ttroyal.mamusique.playlists.PlaylistCovers
import com.ttroyal.mamusique.reco.SharedSettings
import com.ttroyal.mamusique.ui.theme.AppColors

/**
 * Profil propre à MaMusique : pseudo, photo et couleur, à la place de ceux de SB'Music. Rien ne change
 * sur le compte SB'Music. Partagé entre les appareils (SharedSettings), comme pc/src/profile.rs et
 * web/public/js/profile.js.
 */
object Profile {
    /** La photo voyage en base64 dans un événement du journal (8 Ko au plus). */
    private const val SIDE = 160
    private const val MAX_BYTES = 5400

    /** Le compte SB'Music, une fois lu par l'accueil. */
    var account by mutableStateOf<User?>(null)

    /** Le pseudo choisi, ou vide : c'est alors celui de SB'Music. */
    val chosenName: String get() = SharedSettings.text(SharedSettings.PROFILE_NAME)
    val name: String get() = chosenName.ifEmpty { account?.name.orEmpty().trim() }
    val photo: String get() = SharedSettings.text(SharedSettings.PROFILE_PHOTO)

    /** Couleur de la pastille, ou null : celle de l'app. */
    val color: Int? get() = PlaylistColors.parse(SharedSettings.text(SharedSettings.PROFILE_COLOR))

    fun rename(s: String) { cleanProfileName(s).let { if (it != chosenName) SharedSettings.setText(SharedSettings.PROFILE_NAME, it) } }
    fun recolor(c: Int?) = SharedSettings.setText(SharedSettings.PROFILE_COLOR, c?.let(PlaylistColors::hex).orEmpty())
    fun removePhoto() = SharedSettings.setText(SharedSettings.PROFILE_PHOTO, "")

    /** Recadre et allège l'image choisie (hors du thread principal). */
    fun prepare(resolver: ContentResolver, uri: Uri): String =
        Base64.encodeToString(PlaylistCovers.squareJpeg(resolver, uri, SIDE, MAX_BYTES), Base64.NO_WRAP)

    fun setPhoto(base64: String) = SharedSettings.setText(SharedSettings.PROFILE_PHOTO, base64)
}

/** La pastille du compte : photo, sinon initiale sur sa couleur. */
@Composable
fun ProfileFace(size: Dp, onClick: (() -> Unit)? = null) {
    val color = Profile.color
    val photo = Profile.photo
    val image = remember(photo) {
        if (photo.isEmpty()) null else runCatching { Base64.decode(photo, Base64.DEFAULT).let { BitmapFactory.decodeByteArray(it, 0, it.size) }?.asImageBitmap() }.getOrNull()
    }
    Box(
        Modifier.size(size).clip(CircleShape).background(color?.let { Color(it) } ?: AppColors.Accent)
            .let { if (onClick != null) it.clickable(role = Role.Button, onClickLabel = "Ton compte et réglages", onClick = onClick) else it },
        contentAlignment = Alignment.Center,
    ) {
        val name = Profile.name
        val initial = if (name.isEmpty()) "M" else name.substring(0, name.offsetByCodePoints(0, 1)).uppercase()
        Text(initial, color = if (color != null) AppColors.Text else AppColors.OnAccent, fontWeight = FontWeight.Bold, fontSize = (size.value * 0.38f).sp)
        if (image != null) Image(image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else if (color == null) Profile.account?.image?.let { AsyncImage(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    }
}
