package com.ttroyal.mamusique

import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import com.ttroyal.mamusique.api.*
import com.ttroyal.mamusique.player.*
import com.ttroyal.mamusique.playlists.*
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.ui.components.*
import com.ttroyal.mamusique.ui.screens.*
import com.ttroyal.mamusique.ui.theme.MaMusiqueTheme
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w390dp-h844dp-xhdpi")
class ShotsTest {
    @get:Rule val rule = createComposeRule()
    private val app get() = MaMusiqueApp.instance
    private val art = listOf("drawn:disque::#2E7D6B", "drawn:vagues::#B5562B", "drawn:bandes::#4A5A8A", "drawn:uni:lune:#A87820")
    private val tracks = List(8) { Track("t$it", "Titre numéro ${it + 1}", "Artiste ${it + 1}", duration = 200.0 + it, thumbnail = art[it % 4]) }

    private fun data() {
        org.robolectric.Shadows.shadowOf(app).declareComponentUnbindable(android.content.ComponentName(app, PlaybackService::class.java))
        val lists = listOf(Playlist("p1", "Road trip", null, 8), Playlist("p2", "Du soir", null, 8), Playlist("p3", "Sans réglage", null, 8))
        PageCache.put("myPlaylists", lists)
        lists.forEach { val p = PlaylistPage(it, tracks); PageCache.put("playlist:${it.id}", p); PlaylistImages.learn(it.id, p) }
    }

    private fun settle() { repeat(12) { Thread.sleep(120); rule.mainClock.advanceTimeBy(300); rule.waitForIdle() } }
    private fun shot(name: String) {
        settle()
        val f = File("build/shots/$name.jpg").apply { parentFile!!.mkdirs() }
        rule.onRoot().captureToImage().asAndroidBitmap().let { b -> f.outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 72, it) } }
    }
    private fun show(content: @Composable () -> Unit) = rule.setContent { MaMusiqueTheme { Box(Modifier.fillMaxSize()) { content() } } }

    @Test fun page() {
        data()
        PlaylistStyles.save("p1", PlaylistStyle(description = "Fenêtres ouvertes, volume à fond.", kind = CoverKind.DRAWN, icon = "route", color = "#B5562B", tintPlayer = true, transition = Transition.DJ, transitionSecs = 12), false)
        val player = PlayerConnection(app)
        show {
            Column {
                Box(Modifier.weight(1f)) { PlaylistScreen("p1", app.api, player) {} }
                MiniPlayer(PlayerUiState(queue = tracks, index = 0, playlist = "p1"), player, {}) {}
            }
        }
        shot("page")
    }

    @Test fun pageMosaique() {
        data()
        PlaylistStyles.save("p2", PlaylistStyle(kind = CoverKind.MOSAIC), false)
        val player = PlayerConnection(app)
        show { PlaylistScreen("p2", app.api, player) {} }
        shot("mosaique")
    }

    @Test fun pageSansReglage() {
        data()
        val player = PlayerConnection(app)
        show { PlaylistScreen("p3", app.api, player) {} }
        shot("sans")
    }

    @Test fun editeur() {
        data()
        PlaylistEditor.open("p2", "Du soir", null) {}
        val d = PlaylistEditor.current.value!!
        show { PlaylistEditorScreen(d, app.api) }
        shot("ed0")
        rule.onNodeWithText("Dessinée").performClick()
        rule.onNodeWithContentDescription("Lune").performClick()
        shot("ed1")
        rule.onNodeWithText("Couleur").performClick()
        rule.onNodeWithText("Autre couleur").performClick()
        shot("ed2")
        rule.onNodeWithText("Lecture").performClick()
        rule.onNodeWithText("Fondu").performClick()
        shot("ed3")
        // Photo en largeur, tournée par ses données EXIF.
        val src = Bitmap.createBitmap(900, 600, Bitmap.Config.ARGB_8888).apply { eraseColor(0xFF2060A0.toInt()) }
        for (x in 0 until 900) for (y in 0 until 300) src.setPixel(x, y, 0xFFE0A030.toInt())
        val f = File(app.cacheDir, "p.jpg").apply { outputStream().use { src.compress(Bitmap.CompressFormat.JPEG, 95, it) } }
        android.media.ExifInterface(f.path).apply { setAttribute(android.media.ExifInterface.TAG_ORIENTATION, "6"); saveAttributes() }
        PlaylistEditor.picked(d, Uri.fromFile(f))
        rule.onNodeWithText("Cover").performClick()
        settle()
        assertNull(d.error, d.error)
        assertEquals(CoverKind.PHOTO, d.style.kind)
        shot("ed4")
        PlaylistEditor.save(app.api)
        // Photo pas encore envoyée : pas d'événement.
        assertTrue(EventLog.playlists().isEmpty())
        assertEquals(CoverKind.PHOTO, PlaylistStyles.get("p2")!!.kind)
    }

    @Test fun format() {
        val v = JSONObject("""{"description":"d","cover":{"kind":"drawn","motif":"disque","icon":"lune","photo":null,"neuf":1},"color":"#B5562B","tint_player":true,"transition":"fade","transition_secs":12.0,"shuffle":true,"continue":false,"plus":[2]}""")
        val s = PlaylistStyle.parse(v)
        assertEquals("drawn:disque:lune:#B5562B", s.coverUrl("p", null, emptyList()))
        val back = s.toJson()
        assertEquals("[2]", back.getJSONArray("plus").toString())
        assertEquals(1, back.getJSONObject("cover").getInt("neuf"))
        assertFalse(back.getBoolean("continue")); assertEquals("fade", back.getString("transition")); assertTrue(back.isNull("color").not())
        val odd = PlaylistStyle.parse(JSONObject("""{"cover":{"kind":"hologramme"},"transition":"scratch","color":null}"""))
        assertEquals(CoverKind.DEFAULT, odd.kind); assertEquals(Transition.APP, odd.transition); assertTrue(odd.goOn); assertNull(odd.color)
        assertEquals("#F1946A", PlaylistColors.hex(PlaylistColors.vivid(0xFFB5562B.toInt())))
        // Journal : le plus récent gagne, et l'événement local a le bon format.
        PlaylistStyles.save("pj", s, false)
        val e = EventLog.playlists().single()
        assertEquals("playlist", e.getString("type")); assertEquals("pj", e.getJSONObject("playlist").getString("id"))
        fun ev(at: Long, d: String) = JSONObject().put("type", "playlist").put("at", at).put("playlist", JSONObject().put("id", "pj")).put("settings", JSONObject().put("description", d))
        EventLog.apply(listOf(ev(5, "vieux"))); assertEquals("d", PlaylistStyles.get("pj")!!.description)
        EventLog.apply(listOf(ev(e.getLong("at") + 5, "neuf"))); assertEquals("neuf", PlaylistStyles.get("pj")!!.description)
        // Le titre garde sa playlist, la suite automatique n'en a pas.
        assertEquals("p1", tracks[0].toMediaItem(playlist = "p1").playlistId)
        assertNull(tracks[0].toMediaItem(auto = true, playlist = "p1").playlistId)
    }
}
