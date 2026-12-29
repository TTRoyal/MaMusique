package com.ttroyal.mamusique.player

import android.app.PendingIntent
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.Player
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.RenderersFactory
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.audio.MediaCodecAudioRenderer
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.metadata.MetadataRenderer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.extractor.DefaultExtractorsFactory
import android.os.Bundle
import androidx.media3.session.CommandButton
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaLibraryService.LibraryParams
import androidx.media3.session.MediaLibraryService.MediaLibrarySession
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import com.ttroyal.mamusique.auto.AutoLibrary
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.guava.future
import kotlinx.coroutines.launch
import com.ttroyal.mamusique.MainActivity
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.SbApi
import com.ttroyal.mamusique.devices.Act
import com.ttroyal.mamusique.discord.DiscordStatus
import com.ttroyal.mamusique.onair.Directory
import com.ttroyal.mamusique.onair.OnAir
import com.ttroyal.mamusique.onair.isOnAirId
import com.ttroyal.mamusique.reco.EventLog
import com.ttroyal.mamusique.reco.SharedSettings
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import java.io.File

/**
 * Service de lecture : garde ExoPlayer vivant en arrière-plan et publie une MediaSession
 * (notification + contrôles écran verrouillé, casque Bluetooth, montre…).
 * C'est aussi une bibliothèque parcourable : Android Auto y lit les onglets, listes et la recherche.
 */
class PlaybackService : MediaLibraryService() {
    private var session: MediaLibrarySession? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var library: AutoLibrary
    private val devices get() = (application as MaMusiqueApp).devices

    /** Le titre en cours est-il liké ? (bouton cœur d'Android Auto et de la notification) */
    private var currentLiked = false
    private lateinit var memory: PlaybackMemory
    private var mixer: DjMixer? = null
    private var smartQueue: SmartQueue? = null
    private var onAir: OnAirPlayer? = null
    private var recovery: Recovery? = null

    /** Lecteur audio seul, avec les mix DJ montés juste avant la sortie. */
    @OptIn(UnstableApi::class)
    private fun audioOnly(sink: DjSink) = RenderersFactory { handler, _, audioListener, _, metadataOutput ->
        arrayOf(
            MediaCodecAudioRenderer(this, MediaCodecSelector.DEFAULT, handler, audioListener, sink),
            // Titre à l'antenne des radios.
            MetadataRenderer(metadataOutput, handler.looper),
        )
    }

    /** Copie un titre (depuis le cache s'il y est) pour l'analyser ou le mixer. */
    @OptIn(UnstableApi::class)
    private fun download(from: DataSource.Factory, id: String, to: File) {
        val ds = from.createDataSource()
        try {
            ds.open(DataSpec(Uri.parse(SbApi.streamUrl(id))))
            to.outputStream().use { out ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    val n = ds.read(buf, 0, buf.size)
                    if (n < 0) break
                    out.write(buf, 0, n)
                }
            }
        } finally {
            ds.close()
        }
    }

    private val handler = Handler(Looper.getMainLooper())

    /** Pendant la lecture, la position est mémorisée toutes les 10 s. */
    private val savePositionTick: Runnable = object : Runnable {
        override fun run() {
            val p = session?.player ?: return
            memory.savePosition(p.currentPosition)
            if (p.isPlaying) handler.postDelayed(this, 10_000)
        }
    }

    private fun saveQueue(p: Player) {
        memory.save(p)
    }

    @OptIn(UnstableApi::class)
    override fun onCreate() {
        super.onCreate()
        val app = application as MaMusiqueApp
        // Notification de lecture : la note du logo MaMusique.
        setMediaNotificationProvider(
            androidx.media3.session.DefaultMediaNotificationProvider.Builder(this).build()
                .apply { setSmallIcon(com.ttroyal.mamusique.R.drawable.ic_notification) },
        )

        val streamClient = app.http.newBuilder().addInterceptor(MusicRequests(app.tokenStore)).build()

        // Cache disque des flux : un titre déjà écouté (ou préchargé) redémarre sans réseau.
        val music = CacheDataSource.Factory()
            .setCache(StreamCache.get(this))
            .setUpstreamDataSourceFactory(OkHttpDataSource.Factory(streamClient))
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
        val dataSource = StreamDataSource.Factory(music, OkHttpDataSource.Factory(Directory.http))
        // Podcasts en AAC brut : on peut aussi s'y déplacer.
        val extractors = DefaultExtractorsFactory().setConstantBitrateSeekingEnabled(true)

        // Démarrage rapide : on lance la lecture dès 0,5 s de son en mémoire (2,5 s par défaut).
        // 2 min d'avance : pendant un mix, la fin du titre et le début du suivant défilent d'un coup.
        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(120_000, 120_000, 500, 1_500)
            .setPrioritizeTimeOverSizeThresholds(true)
            .build()

        val sink = DjSink(DefaultAudioSink.Builder(this).build())
        val player = ExoPlayer.Builder(this)
            .setRenderersFactory(audioOnly(sink))
            .setMediaSourceFactory(DefaultMediaSourceFactory(dataSource, extractors))
            .setLoadControl(loadControl)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(C.USAGE_MEDIA)
                    .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
                    .build(),
                /* handleAudioFocus = */ true,
            )
            .setHandleAudioBecomingNoisy(true) // pause si on débranche le casque
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        mixer = DjMixer(this, player, sink, DjAnalyzer(this) { id, to -> download(music, id, to) })

        smartQueue = SmartQueue(player, app.reco, scope, mixer).also(player::addListener)
        app.party.attach(player, mixer)
        app.devices.attach(player, mixer)
        SleepTimer.attach(player, mixer)

        // Reprise : on recharge la dernière file, en pause, à la dernière position.
        memory = PlaybackMemory(this)
        if (app.tokenStore.tokens.value != null) {
            // Soirée interrompue par l'arrêt de l'app : on rend la file d'avant.
            val aside = PlaybackMemory(this, PlaybackMemory.PARTY)
            (aside.load() ?: memory.load())?.let { saved ->
                player.setMediaItems(saved.items(), saved.index, saved.positionMs)
                player.shuffleModeEnabled = saved.shuffle
                player.repeatMode = saved.repeatMode
            }
            aside.clear()
        }
        onAir = OnAirPlayer(player).also(player::addListener)
        recovery = Recovery(player).also(player::addListener)
        player.addListener(object : Player.Listener {
            override fun onEvents(p: Player, events: Player.Events) {
                if (events.containsAny(
                        Player.EVENT_TIMELINE_CHANGED,
                        Player.EVENT_MEDIA_ITEM_TRANSITION,
                        Player.EVENT_SHUFFLE_MODE_ENABLED_CHANGED,
                        Player.EVENT_REPEAT_MODE_CHANGED,
                    )
                ) saveQueue(p)
                // Historique local : chaque titre qui commence vraiment à jouer.
                if (p.isPlaying && events.containsAny(Player.EVENT_IS_PLAYING_CHANGED, Player.EVENT_MEDIA_ITEM_TRANSITION)) {
                    // L'historique nourrit les recommandations : on n'y met pas les titres d'une soirée
                    // ni ceux écoutés pendant une pause.
                    if (!MaMusiqueApp.instance.party.active && !SharedSettings.recoPaused) p.currentMediaItem?.takeIf { !isOnAirId(it.mediaId) }?.let { PlayHistory.record(it.toTrack()) }
                }
                if (events.contains(Player.EVENT_IS_PLAYING_CHANGED)) {
                    PlaybackStatus.playing.value = p.isPlaying
                    memory.savePosition(p.currentPosition)
                    handler.removeCallbacks(savePositionTick)
                    if (p.isPlaying) handler.postDelayed(savePositionTick, 10_000)
                }
            }
        })

        val openApp = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        library = AutoLibrary(this)
        session = MediaLibrarySession.Builder(this, shared(mixer?.forSession() ?: player), LibraryCallback())
            .setSessionActivity(openApp)
            .setMediaButtonPreferences(buttons(player))
            .build()

        // Boutons cœur et aléatoire : mis à jour à chaque titre et à chaque changement d'aléatoire.
        player.addListener(object : Player.Listener {
            override fun onEvents(p: Player, events: Player.Events) {
                if (events.contains(Player.EVENT_MEDIA_ITEM_TRANSITION)) refreshLiked(p)
                if (events.containsAny(Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_TIMELINE_CHANGED)) shareQueueArtwork(p)
                if (events.containsAny(Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_SHUFFLE_MODE_ENABLED_CHANGED)) {
                    session?.setMediaButtonPreferences(buttons(p))
                }
            }
        })
        // Radio ou podcast gardé depuis l'appli ou un autre appareil.
        scope.launch { combine(OnAir.stations, OnAir.shows) { _, _ -> }.collect { refreshLiked(player) } }
        DiscordStatus.follow(this, player, PlaybackStatus.playing, scope)
        // Épisode avancé sur un autre appareil.
        scope.launch { OnAir.moved.collect { onAir?.follow() } }
    }

    /**
     * Notification, écran verrouillé, casque, voiture : comme les boutons de l'appli, ils agissent sur ta
     * musique, même si elle est sur un autre appareil, et non sur l'ancienne file de ce téléphone.
     */
    @OptIn(UnstableApi::class)
    private fun shared(player: Player): Player = object : ForwardingPlayer(player) {
        private fun start() {
            if (!devices.act(Act.START, "play")) super.play()
        }

        override fun play() {
            if (devices.asleep) scope.launch { devices.catchUpMusic(); start() } else start()
        }

        override fun setPlayWhenReady(on: Boolean) = if (on) play() else super.setPlayWhenReady(false)
        override fun seekToNext() { if (!devices.act(Act.SKIP, "next")) super.seekToNext() }
        override fun seekToNextMediaItem() { if (!devices.act(Act.SKIP, "next")) super.seekToNextMediaItem() }
        override fun seekToPrevious() { if (!devices.act(Act.SKIP, "previous")) { devices.dropCutBefore(); super.seekToPrevious() } }
        override fun seekToPreviousMediaItem() {
            if (devices.act(Act.SKIP, "previous")) return
            devices.dropCutBefore()
            if (hasPreviousMediaItem()) super.seekToPreviousMediaItem() else super.seekTo(0)
        }
    }

    /* ---------- Boutons en plus : j'aime et aléatoire ---------- */

    private fun buttons(p: Player): List<CommandButton> = listOf(
        CommandButton.Builder(if (p.shuffleModeEnabled) CommandButton.ICON_SHUFFLE_ON else CommandButton.ICON_SHUFFLE_OFF)
            .setDisplayName(if (p.shuffleModeEnabled) "Aléatoire activé" else "Lecture aléatoire")
            .setSessionCommand(CMD_SHUFFLE)
            .build(),
        CommandButton.Builder(if (currentLiked) CommandButton.ICON_HEART_FILLED else CommandButton.ICON_HEART_UNFILLED)
            .setDisplayName(if (currentLiked) "Retirer des titres likés" else "J'aime")
            .setSessionCommand(CMD_LIKE)
            .build(),
    )

    /** Android Auto affiche aussi les pochettes de la file : on lui ouvre celles des prochains titres. */
    private fun shareQueueArtwork(p: Player) {
        val pkg = library.caller ?: return
        val from = p.currentMediaItemIndex.coerceAtLeast(0)
        for (i in from until minOf(p.mediaItemCount, from + 30)) {
            val uri = p.getMediaItemAt(i).mediaMetadata.artworkUri ?: continue
            if (uri.scheme == "content") runCatching { grantUriPermission(pkg, uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
    }

    private fun refreshLiked(p: Player) {
        val id = p.currentMediaItem?.mediaId ?: return
        scope.launch {
            val onAir = p.currentMediaItem?.takeIf { isOnAirId(id) }?.toTrack()
            val liked = if (onAir != null) OnAir.isLiked(onAir) else runCatching {
                (application as MaMusiqueApp).api.areLiked(listOf(id)).firstOrNull()
            }.getOrNull() ?: false
            if (session?.player?.currentMediaItem?.mediaId == id) {
                currentLiked = liked
                session?.let { it.setMediaButtonPreferences(buttons(it.player)) }
            }
        }
    }

    private fun toggleLiked() {
        val p = session?.player ?: return
        val track = p.currentMediaItem?.toTrack() ?: return
        val id = track.id
        val next = !currentLiked
        if (isOnAirId(id)) return OnAir.like(track, next)
        currentLiked = next
        session?.setMediaButtonPreferences(buttons(p))
        scope.launch {
            val ok = runCatching { (application as MaMusiqueApp).api.setLiked(listOf(id), next) }.isSuccess
            if (ok) EventLog.like(track, next)
            if (!ok && p.currentMediaItem?.mediaId == id) {
                currentLiked = !next
                session?.setMediaButtonPreferences(buttons(p))
            }
        }
    }

    /**
     * Lien entre la session et l'extérieur (appli, notification, Android Auto).
     * - Les MediaItem envoyés par l'interface peuvent arriver sans leur URI : on la reconstruit.
     * - Android Auto parcourt [AutoLibrary] et demande de jouer ses éléments (`play|…`, `shuffle|…`)
     *   ou une recherche vocale (« Ok Google, mets … sur MaMusique »).
     */
    private inner class LibraryCallback : MediaLibrarySession.Callback {
        override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo): MediaSession.ConnectionResult =
            MediaSession.ConnectionResult.AcceptedResultBuilder(session)
                .setAvailableSessionCommands(
                    MediaSession.ConnectionResult.DEFAULT_SESSION_AND_LIBRARY_COMMANDS.buildUpon()
                        .add(CMD_LIKE).add(CMD_SHUFFLE).build(),
                )
                .build()

        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            when (customCommand.customAction) {
                CMD_LIKE.customAction -> toggleLiked()
                CMD_SHUFFLE.customAction -> session.player.shuffleModeEnabled = !session.player.shuffleModeEnabled
                else -> return Futures.immediateFuture(SessionResult(SessionError.ERROR_NOT_SUPPORTED))
            }
            return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }

        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
        ): ListenableFuture<MutableList<MediaItem>> {
            if (mediaItems.none { AutoLibrary.isAutoId(it.mediaId) || isSearch(it) }) {
                return Futures.immediateFuture(mediaItems.map { it.withStream() }.toMutableList())
            }
            return scope.future {
                mediaItems.flatMap { item ->
                    when {
                        isSearch(item) -> library.playFromSearch(item.requestMetadata.searchQuery.orEmpty())
                        AutoLibrary.isAutoId(item.mediaId) -> library.resolve(item.mediaId)?.let { (list, i) -> list.drop(i) } ?: emptyList()
                        else -> listOf(item.withStream())
                    }
                }.toMutableList()
            }
        }

        override fun onSetMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
            startIndex: Int,
            startPositionMs: Long,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
            val single = mediaItems.singleOrNull()
            // Un titre ou « Lecture aléatoire » touché dans Android Auto : toute la liste part dans la file.
            if (single != null && AutoLibrary.isAutoId(single.mediaId)) {
                return scope.future {
                    val (list, index) = library.resolve(single.mediaId)
                        ?: throw IllegalStateException("Titre introuvable")
                    devices.soundHere()
                    if (single.mediaId.startsWith(AutoLibrary.SHUFFLE)) mediaSession.player.shuffleModeEnabled = false
                    MediaSession.MediaItemsWithStartPosition(list, index, 0L)
                }
            }
            if (single != null && isSearch(single)) {
                return scope.future {
                    val list = library.playFromSearch(single.requestMetadata.searchQuery.orEmpty())
                    if (list.isEmpty()) throw IllegalStateException("Rien trouvé")
                    devices.soundHere()
                    MediaSession.MediaItemsWithStartPosition(list, 0, 0L)
                }
            }
            return super.onSetMediaItems(mediaSession, controller, mediaItems, startIndex, startPositionMs)
        }

        /** Recherche vocale : un élément vide qui ne porte que la requête. */
        private fun isSearch(item: MediaItem) = item.mediaId.isEmpty() && item.requestMetadata.searchQuery != null

        /* ---------- Bibliothèque (Android Auto) ---------- */

        private fun notLoggedIn() = SessionError(
            SessionError.ERROR_SESSION_AUTHENTICATION_EXPIRED,
            "Connecte-toi à MaMusique sur ton téléphone.",
        )

        override fun onGetLibraryRoot(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<MediaItem>> = Futures.immediateFuture(
            LibraryResult.ofItem(library.root(), LibraryParams.Builder().setExtras(library.rootExtras()).build()),
        )

        override fun onGetItem(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            mediaId: String,
        ): ListenableFuture<LibraryResult<MediaItem>> = Futures.immediateFuture(
            if (mediaId == AutoLibrary.ROOT) LibraryResult.ofItem(library.root(), null)
            else LibraryResult.ofError<MediaItem>(SessionError.ERROR_BAD_VALUE),
        )

        override fun onGetChildren(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            parentId: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
            if (!library.loggedIn && parentId != AutoLibrary.ROOT) {
                return Futures.immediateFuture(LibraryResult.ofError<ImmutableList<MediaItem>>(notLoggedIn()))
            }
            library.caller = browser.packageName
            if (page == 0) library.forget(parentId)
            return scope.future {
                try {
                    val all = library.children(parentId)
                    LibraryResult.ofItemList(paged(all, page, pageSize), params)
                } catch (e: Exception) {
                    LibraryResult.ofError<ImmutableList<MediaItem>>(SessionError(SessionError.ERROR_IO, "Chargement impossible. Vérifie la connexion du téléphone."))
                }
            }
        }

        override fun onSearch(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<Void>> {
            if (!library.loggedIn) return Futures.immediateFuture(LibraryResult.ofError<Void>(notLoggedIn()))
            library.caller = browser.packageName
            scope.launch {
                val count = runCatching { library.children(AutoLibrary.SEARCH + query).size }.getOrDefault(0)
                session.notifySearchResultChanged(browser, query, count, params)
            }
            return Futures.immediateFuture(LibraryResult.ofVoid())
        }

        override fun onGetSearchResult(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> = scope.future {
            try {
                LibraryResult.ofItemList(paged(library.children(AutoLibrary.SEARCH + query), page, pageSize), params)
            } catch (e: Exception) {
                LibraryResult.ofError<ImmutableList<MediaItem>>(SessionError(SessionError.ERROR_IO, "Recherche impossible."))
            }
        }

        private fun paged(all: List<MediaItem>, page: Int, pageSize: Int): List<MediaItem> {
            if (pageSize <= 0 || pageSize == Int.MAX_VALUE) return all
            val from = page.toLong() * pageSize
            if (from >= all.size) return emptyList()
            return all.subList(from.toInt(), minOf(all.size, from.toInt() + pageSize))
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? = session

    /** Si l'utilisateur ferme l'app depuis les récents et que rien ne joue, on s'arrête. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        session?.player?.let(::saveQueue)
        val player = session?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) stopSelf()
    }

    override fun onDestroy() {
        handler.removeCallbacks(savePositionTick)
        (application as MaMusiqueApp).party.detach()
        (application as MaMusiqueApp).devices.detach()
        SleepTimer.release()
        onAir?.release()
        onAir = null
        recovery?.release()
        recovery = null
        smartQueue?.release()
        smartQueue = null
        mixer?.release()
        mixer = null
        session?.player?.let { if (it.mediaItemCount > 0) saveQueue(it) }
        session?.run {
            player.release()
            release()
        }
        session = null
        scope.cancel()
        super.onDestroy()
    }

    private companion object {
        val CMD_LIKE = SessionCommand("mamusique.LIKE", Bundle.EMPTY)
        val CMD_SHUFFLE = SessionCommand("mamusique.SHUFFLE", Bundle.EMPTY)
    }
}

/** Lecture en cours ou non, lisible partout dans l'app (ex. : ne pas proposer de mise à jour pendant l'écoute). */
object PlaybackStatus {
    val playing = kotlinx.coroutines.flow.MutableStateFlow(false)
}
