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
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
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
}

private data class Tab(val route: String, val label: String, val icon: ImageVector)

private val tabs = listOf(
    Tab(Routes.HOME, "Accueil", Icons.Filled.Home),
    Tab(Routes.SEARCH, "Recherche", Icons.Filled.Search),
    Tab(Routes.LIBRARY, "Bibliothèque", Icons.Filled.LibraryMusic),
)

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

    Scaffold(
        containerColor = AppColors.Bg,
        contentWindowInsets = WindowInsets(0),
        bottomBar = {
            if (route != Routes.PLAYER) {
                Column {
                    MiniPlayer(playerState, player) { nav.navigate(Routes.PLAYER) }
                    NavigationBar(containerColor = AppColors.Surface) {
                        tabs.forEach { tab ->
                            val selected = entry?.destination?.route == tab.route
                            NavigationBarItem(
                                selected = selected,
                                onClick = { nav.switchTab(tab.route) },
                                icon = { Icon(tab.icon, null) },
                                label = { Text(tab.label) },
                                colors = NavigationBarItemDefaults.colors(
                                    selectedIconColor = AppColors.Text,
                                    selectedTextColor = AppColors.Text,
                                    unselectedIconColor = AppColors.TextMuted,
                                    unselectedTextColor = AppColors.TextMuted,
                                    indicatorColor = AppColors.SurfaceAlt,
                                ),
                            )
                        }
                    }
                }
            }
        },
    ) { padding ->
        NavHost(
            navController = nav,
            startDestination = Routes.HOME,
            modifier = Modifier.padding(padding).statusBarsPadding(),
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
            composable(Routes.HOME) { HomeScreen(api, player, toAlbum, onLogout = { player.stopAndClear(); PageCache.clear(); app.auth.logout() }) }
            composable(Routes.SEARCH) { SearchScreen(api, player, toAlbum, toArtist) }
            composable(Routes.LIBRARY) { LibraryScreen(api, player, toPlaylist) }
            composable(Routes.ALBUM) { AlbumScreen(it.arguments?.getString("id").orEmpty(), api, player, { nav.popBackStack() }, toArtist) }
            composable(Routes.ARTIST) { ArtistScreen(it.arguments?.getString("id").orEmpty(), api, player, { nav.popBackStack() }, toAlbum) }
            composable(Routes.PLAYLIST) { PlaylistScreen(it.arguments?.getString("id").orEmpty(), api, player, { nav.popBackStack() }) }
            composable(Routes.PLAYER) {
                PlayerScreen(api, player, onClose = { nav.popBackStack() }, onArtist = {
                    nav.popBackStack()
                    toArtist(it)
                })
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
