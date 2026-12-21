package com.ttroyal.mamusique

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Scaffold
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.lifecycleScope
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.MiniPlayer
import com.ttroyal.mamusique.update.UpdatePrompt
import com.ttroyal.mamusique.ui.components.NavTab
import com.ttroyal.mamusique.ui.components.PillNavBar
import com.ttroyal.mamusique.ui.screens.LikedScreen
import com.ttroyal.mamusique.ui.screens.MixScreen
import com.ttroyal.mamusique.ui.screens.RecentScreen
import com.ttroyal.mamusique.ui.components.TrackActionsHost
import androidx.compose.foundation.layout.navigationBarsPadding
import com.ttroyal.mamusique.ui.components.PageCache
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import com.ttroyal.mamusique.ui.screens.AlbumScreen
import com.ttroyal.mamusique.ui.screens.ArtistScreen
import com.ttroyal.mamusique.ui.screens.HomeScreen
import com.ttroyal.mamusique.ui.screens.LibraryScreen
import com.ttroyal.mamusique.ui.screens.LoginScreen
import com.ttroyal.mamusique.ui.screens.PlayerScreen
import com.ttroyal.mamusique.ui.screens.PlaylistScreen
import com.ttroyal.mamusique.ui.screens.SearchScreen
import com.ttroyal.mamusique.ui.theme.AppColors
import com.ttroyal.mamusique.ui.theme.MaMusiqueTheme
import kotlinx.coroutines.launch
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.verticalScroll

class MainActivity : ComponentActivity() {
    private val app get() = application as MaMusiqueApp

    private val askNotifications =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { /* rien à faire */ }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        handleIntent(intent)
        // Android 13+ : la notification de lecture a besoin de cette permission.
        if (Build.VERSION.SDK_INT >= 33) askNotifications.launch(Manifest.permission.POST_NOTIFICATIONS)

        setContent {
            MaMusiqueTheme {
                val tokens by app.tokenStore.tokens.collectAsState()
                Box(Modifier.fillMaxSize().background(AppColors.Bg)) {
                    if (tokens == null) LoginScreen(app.auth) else MainApp(app)
                    UpdatePrompt(app.updater)
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIntent(intent)
    }

    /** Retour du navigateur après connexion : com.mamusique.app://callback?code=… */
    private fun handleIntent(intent: Intent?) {
        val uri = intent?.data ?: return
        if (uri.scheme == Config.REDIRECT_SCHEME && uri.host == "callback") {
            intent.data = null
            lifecycleScope.launch { app.auth.handleRedirect(uri) }
        }
    }
}

private object Routes {
    const val HOME = "home"
    const val SEARCH = "search"
    const val LIBRARY = "library"
    const val PLAYER = "player"
    const val ALBUM = "album/{id}"
    const val ARTIST = "artist/{id}"
    const val PLAYLIST = "playlist/{id}"
    const val LIKED = "liked"
    const val RECENT = "recent"
    const val MIX = "mix"
}

private val tabs = listOf(
    NavTab(Routes.HOME, "Accueil", Icons.Filled.Home),
    NavTab(Routes.SEARCH, "Recherche", Icons.Filled.Search),
    NavTab(Routes.LIBRARY, "Bibliothèque", Icons.Filled.LibraryMusic),
)

/** Les onglets principaux ont leur contenu sous la barre d'état ; les pages de détail la colorent. */
@Composable
private fun TabRoot(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().statusBarsPadding()) { content() }
}

@Composable
private fun MainApp(app: MaMusiqueApp) {
    val context = LocalContext.current
    val player = remember { PlayerConnection(context.applicationContext) }
    DisposableEffect(player) { onDispose { player.release() } }

    val nav = rememberNavController()
    val entry by nav.currentBackStackEntryAsState()
    val route = entry?.destination?.route
    val playerState by player.state.collectAsState()

    val api = app.api
    val toAlbum: (String) -> Unit = { nav.navigate("album/${android.net.Uri.encode(it)}") }
    val toArtist: (String) -> Unit = { nav.navigate("artist/${android.net.Uri.encode(it)}") }
    val toPlaylist: (String) -> Unit = { nav.navigate("playlist/${android.net.Uri.encode(it)}") }
    val toLiked: () -> Unit = { nav.navigate(Routes.LIKED) }
    val toRecent: () -> Unit = { nav.navigate(Routes.RECENT) }
    val toMix: () -> Unit = { nav.navigate(Routes.MIX) }

    // Lecteur plein écran : panneau par-dessus l'app (pas une page de navigation), pour que
    // la page d'en dessous reste visible quand on le fait glisser vers le bas.
    var playerOpen by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(false) }
    androidx.activity.compose.BackHandler(playerOpen) { playerOpen = false }
    val baseOpenArtist = rememberArtistOpener(api, toArtist)
    val openArtist: (String?, String, String?) -> Unit = { id, name, trackId -> playerOpen = false; baseOpenArtist(id, name, trackId) }
    val toAlbumClosing: (String) -> Unit = { playerOpen = false; toAlbum(it) }
    val toArtistClosing: (String) -> Unit = { playerOpen = false; toArtist(it) }
    // Retour dans l'app : on recharge les playlists (modifiées ailleurs, ex. sur le PC).
    val lifecycleOwner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    androidx.compose.runtime.DisposableEffect(lifecycleOwner) {
        val obs = androidx.lifecycle.LifecycleEventObserver { _, e ->
            if (e == androidx.lifecycle.Lifecycle.Event.ON_START) {
                PageCache.refresh("library", "myPlaylists")
                if (PageCache.ageMs("home") > 120_000) PageCache.refresh("home")
            }
        }
        lifecycleOwner.lifecycle.addObserver(obs)
        onDispose { lifecycleOwner.lifecycle.removeObserver(obs) }
    }
    androidx.compose.runtime.CompositionLocalProvider(com.ttroyal.mamusique.ui.components.LocalOpenArtist provides openArtist) {
    TrackActionsHost(api, player, onAlbum = toAlbumClosing, onArtist = toArtistClosing) {
    Box(Modifier.fillMaxSize()) {
    Scaffold(
        containerColor = AppColors.Bg,
        contentWindowInsets = WindowInsets(0),
        bottomBar = {
            Column(Modifier.background(AppColors.Bg).navigationBarsPadding()) {
                // Mise à jour : bandeau visible sur toutes les pages (au-dessus du mini-lecteur).
                com.ttroyal.mamusique.update.UpdateBanner(Modifier.padding(start = 10.dp, end = 10.dp, bottom = 8.dp))
                MiniPlayer(playerState, player) { playerOpen = true }
                PillNavBar(tabs, current = route, onSelect = { nav.switchTab(it.route) })
            }
        },
    ) { padding ->
        NavHost(
            navController = nav,
            startDestination = Routes.HOME,
            modifier = Modifier.padding(padding),
            // Transitions courtes : la page suivante apparaît tout de suite.
            enterTransition = {
                if (targetState.destination.route == Routes.PLAYER) slideInVertically(tween(250)) { it } + fadeIn(tween(150))
                else fadeIn(tween(180)) + slideInHorizontally(tween(220)) { it / 12 }
            },
            exitTransition = { fadeOut(tween(120)) },
            popEnterTransition = { fadeIn(tween(180)) },
            popExitTransition = {
                if (initialState.destination.route == Routes.PLAYER) slideOutVertically(tween(220)) { it } + fadeOut(tween(200))
                else fadeOut(tween(150)) + slideOutHorizontally(tween(200)) { it / 12 }
            },
        ) {
            composable(Routes.HOME) {
                TabRoot {
                    HomeScreen(api, player, toAlbum, toArtist, toPlaylist, onLiked = toLiked, onRecent = toRecent, onMix = toMix,
                        onLogout = { player.stopAndClear(); PageCache.clear(); app.auth.logout() })
                }
            }
            composable(Routes.SEARCH) { TabRoot { SearchScreen(api, player, toAlbum, toArtist, toPlaylist) } }
            composable(Routes.LIBRARY) { TabRoot { LibraryScreen(api, toPlaylist, toAlbum, toArtist, onLiked = toLiked, onRecent = toRecent) } }
            composable(Routes.ALBUM) { AlbumScreen(it.arguments?.getString("id").orEmpty(), api, player, { nav.popBackStack() }, toArtist) }
            composable(Routes.ARTIST) { ArtistScreen(it.arguments?.getString("id").orEmpty(), api, player, { nav.popBackStack() }, toAlbum, toArtist) }
            composable(Routes.PLAYLIST) { PlaylistScreen(it.arguments?.getString("id").orEmpty(), api, player, { nav.popBackStack() }) }
            composable(Routes.LIKED) { LikedScreen(api, player, { nav.popBackStack() }) }
            composable(Routes.RECENT) { RecentScreen(api, player, { nav.popBackStack() }) }
            composable(Routes.MIX) { MixScreen(api, player, { nav.popBackStack() }) }
        }
    }
    androidx.compose.animation.AnimatedVisibility(
        visible = playerOpen,
        enter = slideInVertically(tween(260)) { it },
        exit = slideOutVertically(tween(220)) { it },
    ) {
        PlayerScreen(api, player, onClose = { playerOpen = false }, onArtist = { id, name, trackId -> openArtist(id, name, trackId) })
    }
    }
    }
    }
}

private fun NavHostController.switchTab(route: String) {
    navigate(route) {
        popUpTo(graph.findStartDestination().id) { saveState = true }
        launchSingleTop = true
        restoreState = true
    }
}

/** Ouvre un artiste par son id ; sans id (cas courant chez SB'Music), sa page est construite par son nom. */
@Composable
private fun rememberArtistOpener(api: com.ttroyal.mamusique.api.SbApi, toArtist: (String) -> Unit): (String?, String, String?) -> Unit =
    remember(api) {
        { id, name, _ ->
            if (id != null) toArtist(id)
            else {
                val first = com.ttroyal.mamusique.api.ArtistNames.split(name).first()
                val key = com.ttroyal.mamusique.api.ArtistNames.id(first)
                com.ttroyal.mamusique.ui.components.Previews.artists[key] = com.ttroyal.mamusique.api.Artist(key, first)
                toArtist(key)
            }
        }
    }
