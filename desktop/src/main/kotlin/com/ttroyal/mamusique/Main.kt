package com.ttroyal.mamusique

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.type
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.graphics.toComposeImageBitmap
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.WindowPlacement
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import coil3.ImageLoader
import coil3.compose.setSingletonImageLoaderFactory
import coil3.disk.DiskCache
import coil3.memory.MemoryCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.crossfade
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.auth.AuthManager
import com.ttroyal.mamusique.auth.TokenStore
import com.ttroyal.mamusique.player.Player
import com.ttroyal.mamusique.player.StreamCache
import com.ttroyal.mamusique.system.AppDirs
import com.ttroyal.mamusique.system.Settings
import com.ttroyal.mamusique.system.SingleInstance
import com.ttroyal.mamusique.system.UrlProtocol
import com.ttroyal.mamusique.ui.AppState
import com.ttroyal.mamusique.ui.LoginScreen
import com.ttroyal.mamusique.ui.MaMusiqueTheme
import com.ttroyal.mamusique.ui.MainShell
import com.ttroyal.mamusique.update.Updater
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okio.Path.Companion.toOkioPath
import java.io.File
import java.util.concurrent.TimeUnit
import kotlin.system.exitProcess

fun main(args: Array<String>) {
    val url = args.firstOrNull { it.startsWith(Config.REDIRECT_SCHEME + ":") }
    // Déjà ouverte ? On lui passe l'URL de connexion (ou on la remet au premier plan) et on s'arrête.
    if (SingleInstance.sendToRunning(url ?: "focus")) exitProcess(0)

    val messages = MutableSharedFlow<String>(extraBufferCapacity = 8)
    SingleInstance.listen { messages.tryEmit(it) }
    UrlProtocol.register()

    val http = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .build()
    val tokens = TokenStore(http)
    val auth = AuthManager(tokens, http)
    val api = SbApi(http, tokens)
    val player = Player(StreamCache(http, tokens))
    val updater = Updater(http).also { it.start() }
    val app = AppState(api, player, auth, updater)
    auth.requireCurrentScopes()

    val appIcon = BitmapPainter(
        org.jetbrains.skia.Image.makeFromEncoded(AppState::class.java.getResourceAsStream("/icon.png")!!.readBytes()).toComposeImageBitmap(),
    )

    application {
        setSingletonImageLoaderFactory { ctx ->
            ImageLoader.Builder(ctx)
                .components { add(OkHttpNetworkFetcherFactory(callFactory = { http })) }
                .memoryCache { MemoryCache.Builder().maxSizeBytes(160L * 1024 * 1024).build() }
                .diskCache { DiskCache.Builder().directory(File(AppDirs.cache, "images").toOkioPath()).maxSizeBytes(300L * 1024 * 1024).build() }
                .crossfade(true)
                .build()
        }
        val maximized = Settings.bool("maximized", false)
        val state = rememberWindowState(
            size = DpSize(Settings.float("width", 1440f).dp, Settings.float("height", 900f).dp),
            placement = if (maximized) WindowPlacement.Maximized else WindowPlacement.Floating,
        )
        fun quit() {
            Settings.put("maximized", (state.placement == WindowPlacement.Maximized).toString())
            if (state.placement == WindowPlacement.Floating) {
                Settings.put("width", state.size.width.value.toString())
                Settings.put("height", state.size.height.value.toString())
            }
            player.shutdown()
            com.ttroyal.mamusique.auth.LoginWindow.shutdown()
            updater.installOnExit(relaunch = false) // mise à jour téléchargée : installée en silence
            exitApplication()
        }
        Window(
            onCloseRequest = ::quit,
            state = state,
            title = "MaMusique",
            icon = appIcon,
            onPreviewKeyEvent = { e ->
                if (e.type != KeyEventType.KeyDown) return@Window false
                when {
                    e.key == Key.MediaPlayPause -> { player.toggle(); true }
                    e.key == Key.MediaNext -> { player.next(); true }
                    e.key == Key.MediaPrevious -> { player.previous(); true }
                    e.isCtrlPressed && e.key == Key.Spacebar -> { player.toggle(); true }
                    e.isCtrlPressed && e.key == Key.DirectionRight -> { player.next(); true }
                    e.isCtrlPressed && e.key == Key.DirectionLeft -> { player.previous(); true }
                    e.isCtrlPressed && e.key == Key.F -> { app.open(com.ttroyal.mamusique.ui.Screen.Search); true }
                    e.key == Key.Escape && app.fullPlayer -> { app.fullPlayer = false; true }
                    else -> false
                }
            },
        ) {
            window.minimumSize = java.awt.Dimension(1100, 700)
            LaunchedEffect(Unit) {
                messages.collect { msg ->
                    window.toFront(); window.requestFocus()
                    if (msg.startsWith(Config.REDIRECT_SCHEME + ":")) auth.handleRedirect(msg)
                }
            }
            if (url != null) LaunchedEffect(Unit) { auth.handleRedirect(url) }
            MaMusiqueTheme { Root(app, tokens) }
        }
    }
}

@Composable
private fun Root(app: AppState, tokens: TokenStore) {
    val t by tokens.tokens.collectAsState()
    if (t == null) {
        LoginScreen(app.auth)
    } else {
        LaunchedEffect(Unit) { app.loadLibrary() }
        MainShell(app)
    }
}
