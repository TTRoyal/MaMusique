package com.ttroyal.mamusique

import android.Manifest
import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Scaffold
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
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
import com.ttroyal.mamusique.discord.DiscordStatus
import com.ttroyal.mamusique.player.PlayerConnection
import com.ttroyal.mamusique.ui.components.BottomDock
import com.ttroyal.mamusique.ui.components.Dock
import com.ttroyal.mamusique.ui.components.LocalDock
import com.ttroyal.mamusique.update.UpdateBanner
import com.ttroyal.mamusique.ui.components.NavTab
import com.ttroyal.mamusique.ui.components.TabIcons
import com.ttroyal.mamusique.ui.screens.LikedScreen
import com.ttroyal.mamusique.ui.screens.ForYouScreen
import com.ttroyal.mamusique.ui.screens.GenreScreen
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
import com.ttroyal.mamusique.ui.screens.Bilan
import com.ttroyal.mamusique.ui.screens.BilanScreen
import com.ttroyal.mamusique.ui.screens.HomeScreen
import com.ttroyal.mamusique.ui.screens.LibraryScreen
import com.ttroyal.mamusique.ui.screens.LoginScreen
import com.ttroyal.mamusique.ui.screens.NeedsMusic
import com.ttroyal.mamusique.ui.screens.PlayerScreen
import com.ttroyal.mamusique.ui.screens.PlaylistScreen
import com.ttroyal.mamusique.ui.screens.PodcastsScreen
import com.ttroyal.mamusique.ui.screens.RadiosScreen
import com.ttroyal.mamusique.ui.screens.ReadyListsScreen
import com.ttroyal.mamusique.ui.screens.ReadyScreen
import com.ttroyal.mamusique.ui.screens.SearchScreen
import com.ttroyal.mamusique.ui.screens.ShowScreen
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
        DiscordStatus.screen(this)
        // Android 13+ : la notification de lecture a besoin de cette permission.
        if (Build.VERSION.SDK_INT >= 33) askNotifications.launch(Manifest.permission.POST_NOTIFICATIONS)

        setContent {
            MaMusiqueTheme {
                val tokens by app.tokenStore.tokens.collectAsState()
                Box(Modifier.fillMaxSize().background(AppColors.Bg)) {
                    if (tokens == null) {
                        LoginScreen(app.auth)
                        UpdateBanner(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(10.dp))
                    } else {
                        MainApp(app)
                    }
                }
            }
        }
    }

    /**
     * Une fois, quand on est connecté : demande à Android de ne pas mettre MaMusique en veille.
     * Sinon le téléphone l'endort quand on ne s'en sert pas, et Android Auto, qui ne la joint plus,
     * la retire de sa liste jusqu'à son prochain redémarrage.
     */
    @android.annotation.SuppressLint("BatteryLife")
    private fun askNoBatteryLimit() {
        if (app.tokenStore.tokens.value == null) return
        val prefs = getSharedPreferences("home", MODE_PRIVATE)
        if (prefs.getBoolean("battery_asked", false)) return
        val power = getSystemService(POWER_SERVICE) as android.os.PowerManager
        if (power.isIgnoringBatteryOptimizations(packageName)) return
        prefs.edit().putBoolean("battery_asked", true).apply()
        runCatching {
            startActivity(
                android.content.Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS)
                    .setData(android.net.Uri.parse("package:$packageName")),
            )
        }
    }

    override fun onStart() {
        super.onStart()
        askNoBatteryLimit()
        app.devices.setForeground(true)
        app.updater.setForeground(true)
        com.ttroyal.mamusique.outage.Outage.setForeground(true)
        app.sync.wake() // les écoutes faites ailleurs depuis la dernière fois
        app.auth.resumeLogin(this)
        app.sync.wake() // ce qui a été écouté ailleurs entre-temps
    }

    override fun onStop() {
        app.devices.setForeground(false)
        app.updater.setForeground(false)
        com.ttroyal.mamusique.outage.Outage.setForeground(false)
        super.onStop()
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
    const val RADIOS = "radios"
    const val PODCASTS = "podcasts"
    const val PLAYER = "player"
    const val ALBUM = "album/{id}"
    const val ARTIST = "artist/{id}"
    const val PLAYLIST = "playlist/{id}"
    const val LIKED = "liked"
    const val RECENT = "recent"
    const val MIX = "mix"
}

private val tabs = listOf(
    NavTab(Routes.HOME, "Accueil", TabIcons.Home),
    NavTab(Routes.SEARCH, "Recherche", TabIcons.Search),
    NavTab(Routes.RADIOS, "Radios", TabIcons.Radio),
    NavTab(Routes.PODCASTS, "Podcasts", TabIcons.Podcasts),
    NavTab(Routes.LIBRARY, "Bibliothèque", TabIcons.Library),
)

/** Les onglets principaux ont leur contenu sous la barre d'état ; les pages de détail la colorent. */
@Composable
private fun TabRoot(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().statusBarsPadding()) { content() }
}

@Composable
private fun MainApp(app: MaMusiqueApp) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val player = remember { PlayerConnection(context.applicationContext) }
    DisposableEffect(player) { onDispose { player.release() } }

    val nav = rememberNavController()
    val entry by nav.currentBackStackEntryAsState()
    val route = entry?.destination?.route
    val playerState by player.state.collectAsState()

    val api = app.api
    // Pages (album, artiste, playlist, likés, récents, mix) : empilées par-dessus les onglets,
    // pour qu'on voie la page d'en dessous quand on les ferme en glissant vers le bas.
    val pages = remember { androidx.compose.runtime.mutableStateListOf<com.ttroyal.mamusique.ui.components.PageEntry>() }
    val push: (String) -> Unit = { pages.add(com.ttroyal.mamusique.ui.components.PageEntry(it)) }
    val popPage: () -> Unit = { pages.lastOrNull { !it.closing }?.closing = true }
    val toAlbum: (String) -> Unit = { push("album:$it") }
    val toArtist: (String) -> Unit = { push("artist:$it") }
    val toPlaylist: (String) -> Unit = { push("playlist:$it") }
    val toLiked: () -> Unit = { push("liked") }
    val toRecent: () -> Unit = { push("recent") }
    val toMix: () -> Unit = { push("mix") }
    val toForYou: (String) -> Unit = { push("pourtoi:$it") }
    val toGenre: (String) -> Unit = { push("style:$it") }
    val toReady: (String) -> Unit = { push("prete:$it") }
    val toReadyLists: () -> Unit = { push("pretes") }
    val toBilan: (String) -> Unit = { push("bilan:$it") }
    val toSearch: () -> Unit = { pages.clear(); nav.switchTab(Routes.SEARCH) }
    val toRadios: () -> Unit = { pages.clear(); nav.switchTab(Routes.RADIOS) }
    val toPodcasts: () -> Unit = { pages.clear(); nav.switchTab(Routes.PODCASTS) }
    val toSettings: () -> Unit = { push("reglages") }
    val logout: () -> Unit = {
        app.party.stopHere()
        Bilan.forget()
        com.ttroyal.mamusique.profile.Profile.account = null
        com.ttroyal.mamusique.api.HeardStyles.forget()
        com.ttroyal.mamusique.ui.screens.HomeRowsData.forget()
        app.reco.forgetWeek()
        app.server.forget()
        app.devices.clear()
        player.stopAndClear()
        PageCache.clear()
        activity?.let(app.auth::logout)
    }
    // Aussi sur la page de panne.
    val profile: @Composable () -> Unit = { com.ttroyal.mamusique.ui.screens.ProfileButton(toSettings, logout) }
    androidx.activity.compose.BackHandler(pages.any { !it.closing }) { popPage() }

    // Lecteur plein écran : panneau par-dessus l'app (pas une page de navigation), pour que
    // la page d'en dessous reste visible quand on le fait glisser vers le bas.
    var playerOpen by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(false) }
    androidx.activity.compose.BackHandler(playerOpen) { playerOpen = false }
    val baseOpenArtist = rememberArtistOpener(api, toArtist)
    val openArtist: (String?, String, String?) -> Unit = { id, name, trackId -> playerOpen = false; baseOpenArtist(id, name, trackId) }
    val toAlbumClosing: (String) -> Unit = { playerOpen = false; toAlbum(it) }
    // Podcasts déjà vus dans une liste : l'en-tête de leur page s'affiche tout de suite.
    val shows = remember { HashMap<String, com.ttroyal.mamusique.onair.Show>() }
    val toShow: (com.ttroyal.mamusique.onair.Show) -> Unit = { if (it.author.isNotEmpty() || it.id !in shows) shows[it.id] = it; playerOpen = false; push("show:${it.id}") }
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
    androidx.compose.runtime.CompositionLocalProvider(com.ttroyal.mamusique.ui.components.LocalOpenArtist provides openArtist, com.ttroyal.mamusique.ui.components.LocalOpenShow provides toShow) {
    TrackActionsHost(api, player, onAlbum = toAlbumClosing, onArtist = toArtistClosing) {
    Box(Modifier.fillMaxSize()) {
    // La page défile derrière la carte du bas : on lui donne sa hauteur.
    var dock by remember { androidx.compose.runtime.mutableStateOf(0.dp) }
    Scaffold(
        containerColor = AppColors.Bg,
        contentWindowInsets = WindowInsets(0),
    ) { padding ->
      androidx.compose.runtime.CompositionLocalProvider(LocalDock provides dock) {
      Box(Modifier.fillMaxSize().padding(padding)) {
        NavHost(
            navController = nav,
            startDestination = Routes.HOME,
            // Transitions courtes entre onglets.
            enterTransition = { fadeIn(tween(180)) },
            exitTransition = { fadeOut(tween(120)) },
            popEnterTransition = { fadeIn(tween(180)) },
            popExitTransition = { fadeOut(tween(150)) },
        ) {
            composable(Routes.HOME) {
                TabRoot { NeedsMusic(toRadios, profile) {
                    HomeScreen(api, player, toAlbum, toArtist, toPlaylist, onLiked = toLiked, onRecent = toRecent, onMix = toMix, onForYou = toForYou, onBilan = toBilan, onGenre = toGenre, onSearch = toSearch, onReady = toReady, onReadyLists = toReadyLists, onShow = toShow, onPodcasts = toPodcasts, onSettings = toSettings, onLogout = logout)
                } }
            }
            composable(Routes.SEARCH) {
                // Onglet Recherche : glisser vers le bas ramène à l'accueil.
                var leaving by remember { androidx.compose.runtime.mutableStateOf(false) }
                com.ttroyal.mamusique.ui.components.SwipeDownPage(
                    closing = leaving, onRequestClose = { leaving = true },
                    onClosed = { nav.switchTab(Routes.HOME) }, animateIn = false,
                ) { TabRoot { NeedsMusic(toRadios, profile) { SearchScreen(api, player, toAlbum, toArtist, toPlaylist, toGenre) } } }
            }
            composable(Routes.LIBRARY) { TabRoot { NeedsMusic(toRadios, profile) { LibraryScreen(api, toPlaylist, toAlbum, toArtist, onLiked = toLiked, onRecent = toRecent, onBilan = { toBilan("") }) } } }
            composable(Routes.RADIOS) { TabRoot { RadiosScreen(player) } }
            composable(Routes.PODCASTS) { TabRoot { PodcastsScreen(player, toShow) } }
        }
        // Pile des pages ouvertes, la dernière au-dessus.
        for (page in pages) {
            androidx.compose.runtime.key(page.key) {
                com.ttroyal.mamusique.ui.components.SwipeDownPage(
                    closing = page.closing,
                    onRequestClose = { page.closing = true },
                    onClosed = { pages.remove(page) },
                ) {
                    val back: () -> Unit = { page.closing = true }
                    val r = page.route
                    // Page faite avec SB'Music, sous la barre d'état quand il est en panne.
                    @Composable fun Music(content: @Composable () -> Unit) = NeedsMusic(toRadios, profile, content)
                    when {
                        r.startsWith("album:") -> Music { AlbumScreen(r.removePrefix("album:"), api, player, back, toArtist) }
                        r.startsWith("artist:") -> Music { ArtistScreen(r.removePrefix("artist:"), api, player, back, toAlbum, toArtist) }
                        r.startsWith("playlist:") -> Music { PlaylistScreen(r.removePrefix("playlist:"), api, player, back) }
                        r.startsWith("show:") -> r.removePrefix("show:").let { ShowScreen(it, shows[it], player, back) }
                        r.startsWith("bilan:") -> BilanScreen(r.removePrefix("bilan:"), player, back, toMix)
                        r.startsWith("pourtoi:") -> Music { ForYouScreen(r.removePrefix("pourtoi:"), api, player, back) }
                        r.startsWith("style:") -> Music { GenreScreen(r.removePrefix("style:"), api, player, back, toArtist) }
                        r.startsWith("prete:") -> Music { ReadyScreen(r.removePrefix("prete:"), api, player, back) }
                        r == "pretes" -> Music { ReadyListsScreen(back, toReady) }
                        r == "liked" -> Music { LikedScreen(api, player, back) }
                        r == "recent" -> Music { RecentScreen(api, player, back) }
                        r == "reglages" -> com.ttroyal.mamusique.ui.screens.SettingsScreen(back)
                        r == "mix" -> Music { MixScreen(api, player, back) }
                    }
                }
            }
        }
      }
      }
    }
    BottomDock(Modifier.align(Alignment.BottomCenter), onHeight = { dock = it }) {
        // Mise à jour : bandeau visible sur toutes les pages (au-dessus du mini-lecteur).
        UpdateBanner(Modifier.padding(bottom = 8.dp))
        com.ttroyal.mamusique.party.PartyBanner(app.party, Modifier.padding(bottom = 8.dp))
        Dock(tabs, route, playerState, player, onOpenPlayer = { playerOpen = true }, onSelect = { pages.clear(); nav.switchTab(it.route) })
    }
    androidx.compose.animation.AnimatedVisibility(
        visible = playerOpen,
        enter = slideInVertically(tween(260)) { it },
        exit = slideOutVertically(tween(220)) { it },
    ) {
        PlayerScreen(api, player, onClose = { playerOpen = false }, onArtist = { id, name, trackId -> openArtist(id, name, trackId) })
    }
    val partyOpen by app.party.screen.collectAsState()
    androidx.activity.compose.BackHandler(partyOpen) { app.party.screen.value = false }
    androidx.compose.animation.AnimatedVisibility(
        visible = partyOpen,
        enter = slideInVertically(tween(260)) { it },
        exit = slideOutVertically(tween(220)) { it },
    ) { com.ttroyal.mamusique.party.PartyScreen(app.party, player, playerState) }
    val recap by Bilan.recap.collectAsState()
    androidx.activity.compose.BackHandler(recap != null) { Bilan.recap.value = null }
    androidx.compose.animation.AnimatedContent(
        targetState = recap,
        transitionSpec = {
            androidx.compose.animation.ContentTransform(slideInVertically(tween(260)) { it }, slideOutVertically(tween(220)) { it }, sizeTransform = null)
        },
        label = "recap",
    ) { d -> if (d != null) com.ttroyal.mamusique.ui.screens.RecapScreen(d, player) }
    val editing by com.ttroyal.mamusique.playlists.PlaylistEditor.current.collectAsState()
    androidx.activity.compose.BackHandler(editing != null) { com.ttroyal.mamusique.playlists.PlaylistEditor.cancel() }
    androidx.compose.animation.AnimatedContent(
        targetState = editing,
        transitionSpec = {
            androidx.compose.animation.ContentTransform(slideInVertically(tween(260)) { it }, slideOutVertically(tween(220)) { it }, sizeTransform = null)
        },
        label = "playlistEditor",
    ) { e -> if (e != null) com.ttroyal.mamusique.playlists.PlaylistEditorScreen(e, api) }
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
