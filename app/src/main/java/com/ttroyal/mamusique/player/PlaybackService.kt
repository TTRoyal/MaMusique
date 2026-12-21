package com.ttroyal.mamusique.player

import android.app.PendingIntent
import android.content.Intent
import android.os.Handler
import android.os.Looper
import androidx.media3.common.Player
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.RenderersFactory
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.audio.MediaCodecAudioRenderer
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.ttroyal.mamusique.MainActivity
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.api.SbApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

/**
 * Service de lecture : garde ExoPlayer vivant en arrière-plan et publie une MediaSession
 * (notification + contrôles écran verrouillé, casque Bluetooth, montre…).
 */
class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null
    private lateinit var memory: PlaybackMemory
    private var mixer: DjMixer? = null

    /** Lecteur audio seul, avec les effets DJ dans la chaîne de sortie. */
    @OptIn(UnstableApi::class)
    private fun audioOnly(fx: DjAudioProcessor) = RenderersFactory { handler, _, audioListener, _, _ ->
        val sink = DefaultAudioSink.Builder(this).setAudioProcessors(arrayOf(fx)).build()
        arrayOf(MediaCodecAudioRenderer(this, MediaCodecSelector.DEFAULT, handler, audioListener, sink))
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
        val tracks = (0 until p.mediaItemCount).map { p.getMediaItemAt(it).toTrack() }
        memory.save(tracks, p.currentMediaItemIndex, p.currentPosition, p.shuffleModeEnabled, p.repeatMode)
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

        // Le flux /streams/:id demande le header Authorization : on l'ajoute à chaque requête,
        // avec un token toujours frais (rafraîchi si besoin).
        val streamClient = app.http.newBuilder()
            .addInterceptor { chain ->
                val token = app.tokenStore.validAccessTokenBlocking()
                val req = chain.request().newBuilder().apply {
                    if (token != null) header("Authorization", "Bearer $token")
                }.build()
                chain.proceed(req)
            }
            .build()

        // Cache disque des flux : un titre déjà écouté (ou préchargé) redémarre sans réseau.
        val dataSource = CacheDataSource.Factory()
            .setCache(StreamCache.get(this))
            .setUpstreamDataSourceFactory(OkHttpDataSource.Factory(streamClient))
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)

        // Démarrage rapide : on lance la lecture dès 0,5 s de son en mémoire (2,5 s par défaut).
        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(15_000, 60_000, 500, 1_500)
            .setPrioritizeTimeOverSizeThresholds(true)
            .build()

        val mainFx = DjAudioProcessor()
        val player = ExoPlayer.Builder(this)
            .setRenderersFactory(audioOnly(mainFx))
            .setMediaSourceFactory(DefaultMediaSourceFactory(dataSource))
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
        // Second lecteur pour les transitions (sans focus audio : il joue avec le premier).
        val auxFx = DjAudioProcessor()
        val auxPlayer = ExoPlayer.Builder(this)
            .setRenderersFactory(audioOnly(auxFx))
            .setMediaSourceFactory(DefaultMediaSourceFactory(dataSource))
            .setLoadControl(
                DefaultLoadControl.Builder().setBufferDurationsMs(15_000, 60_000, 500, 1_500).build(),
            )
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),
                /* handleAudioFocus = */ false,
            )
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        mixer = DjMixer(this, player, mainFx, auxPlayer, auxFx, BeatAnalyzer(this, dataSource))

        // Précharge le début du titre suivant de la file : il démarre instantanément.
        player.preloadConfiguration = ExoPlayer.PreloadConfiguration(10_000_000L)

        // Reprise : on recharge la dernière file, en pause, à la dernière position.
        memory = PlaybackMemory(this)
        if (app.tokenStore.tokens.value != null) {
            memory.load()?.let { saved ->
                player.setMediaItems(saved.tracks.map { it.toMediaItem() }, saved.index, saved.positionMs)
                player.shuffleModeEnabled = saved.shuffle
                player.repeatMode = saved.repeatMode
            }
        }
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
                    p.currentMediaItem?.let { PlayHistory.record(it.toTrack()) }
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
        session = MediaSession.Builder(this, player)
            .setSessionActivity(openApp)
            .setCallback(StreamUriCallback)
            .build()
    }

    /**
     * Les MediaItem envoyés par l'interface peuvent arriver sans leur URI (elle n'est pas
     * toujours transmise au service) : on la reconstruit à partir de l'id du titre.
     */
    private object StreamUriCallback : MediaSession.Callback {
        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
        ): ListenableFuture<MutableList<MediaItem>> =
            Futures.immediateFuture(
                mediaItems.map { item ->
                    if (item.localConfiguration != null) item
                    else item.buildUpon().setUri(SbApi.streamUrl(item.mediaId)).setMimeType("audio/ogg").build()
                }.toMutableList(),
            )
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    /** Si l'utilisateur ferme l'app depuis les récents et que rien ne joue, on s'arrête. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        session?.player?.let(::saveQueue)
        val player = session?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) stopSelf()
    }

    override fun onDestroy() {
        handler.removeCallbacks(savePositionTick)
        mixer?.release()
        mixer = null
        session?.player?.let { if (it.mediaItemCount > 0) saveQueue(it) }
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }
}

/** Lecture en cours ou non, lisible partout dans l'app (ex. : ne pas proposer de mise à jour pendant l'écoute). */
object PlaybackStatus {
    val playing = kotlinx.coroutines.flow.MutableStateFlow(false)
}
