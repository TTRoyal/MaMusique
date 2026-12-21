package com.ttroyal.mamusique.auth

import com.ttroyal.mamusique.Config
import javafx.application.Platform
import javafx.concurrent.Worker
import javafx.scene.Scene
import javafx.scene.image.Image
import javafx.scene.paint.Color
import javafx.scene.web.WebView
import javafx.stage.Stage
import java.io.ByteArrayInputStream
import java.io.InputStream
import java.net.URL
import java.net.URLConnection
import java.net.URLStreamHandler
import java.util.Base64
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Fenêtre de connexion intégrée (WebView JavaFX) : affiche la page SB'Music habillée en Bleu nuit
 * et capte elle-même com.mamusique.app://callback, sans passer par le navigateur ni par Windows.
 */
object LoginWindow {
    @Volatile private var started = false
    @Volatile private var onCallback: ((String) -> Unit)? = null
    private var stage: Stage? = null
    private var done = AtomicBoolean(false)

    /** Démarre JavaFX une fois. Renvoie false si JavaFX n'est pas disponible. */
    private fun ensureStarted(): Boolean {
        if (started) return true
        return try {
            // Le retour com.mamusique.app://… est servi par nous : WebKit ne bute plus sur un schéma inconnu.
            runCatching {
                URL.setURLStreamHandlerFactory { proto ->
                    if (proto.equals(Config.REDIRECT_SCHEME, ignoreCase = true)) CallbackHandler else null
                }
            }
            val latch = CountDownLatch(1)
            Platform.startup { latch.countDown() }
            latch.await(10, TimeUnit.SECONDS)
            Platform.setImplicitExit(false)
            started = true
            true
        } catch (e: IllegalStateException) {
            started = true // déjà démarré
            true
        } catch (e: Throwable) {
            false
        }
    }

    /** Ouvre la fenêtre sur [url]. [callback] reçoit l'URL de retour ; [closed] est appelé si l'utilisateur ferme. */
    fun open(url: String, callback: (String) -> Unit, closed: () -> Unit): Boolean {
        if (!ensureStarted()) return false
        val flag = AtomicBoolean(false)
        done = flag
        onCallback = { u ->
            if (flag.compareAndSet(false, true)) {
                Platform.runLater { stage?.close(); stage = null }
                callback(u)
            }
        }
        Platform.runLater {
            stage?.close()
            val web = WebView()
            web.isContextMenuEnabled = false
            val engine = web.engine
            var reloads = 0
            engine.locationProperty().addListener { _, _, loc ->
                if (loc == null) return@addListener
                if (loc.startsWith(Config.REDIRECT_SCHEME + ":")) { onCallback?.invoke(loc); return@addListener }
                // Après une connexion (Google…), SB'Music renvoie parfois sur son site au lieu de l'autorisation :
                // on relance alors la page d'autorisation, la session étant maintenant ouverte.
                if (isSbMusic(loc) && !isLoginOrAuthorize(loc) && reloads < 3) {
                    reloads++
                    Platform.runLater { engine.load(url) }
                }
            }
            engine.loadWorker.stateProperty().addListener { _, _, st ->
                when (st) {
                    // Page cachée pendant le chargement : pas de flash de la page d'origine avant l'habillage.
                    Worker.State.SCHEDULED, Worker.State.RUNNING -> web.opacity = 0.0
                    Worker.State.SUCCEEDED -> {
                        // Seules les pages SB'Music sont habillées : Google et les autres fournisseurs restent intacts.
                        if (isSbMusic(engine.location)) runCatching { engine.executeScript(script.replace("__AUTH_URL__", jsString(url))) }
                        web.opacity = 1.0
                    }
                    else -> web.opacity = 1.0
                }
            }
            val s = Stage()
            s.title = "Connexion à SB'Music"
            LoginWindow::class.java.getResourceAsStream("/icon.png")?.use { s.icons.add(Image(it)) }
            s.scene = Scene(web, 560.0, 800.0, Color.web("#0B1018"))
            s.setOnHidden { if (!flag.get()) { flag.set(true); closed() } }
            stage = s
            s.show()
            s.toFront()
            engine.load(url)
        }
        return true
    }

    private fun isSbMusic(location: String?): Boolean {
        val host = runCatching { java.net.URI(location).host }.getOrNull()?.lowercase() ?: return false
        return host == "sb-music.com" || host.endsWith(".sb-music.com")
    }

    private fun isLoginOrAuthorize(location: String): Boolean {
        val path = runCatching { java.net.URI(location).path }.getOrNull()?.lowercase().orEmpty()
        return path.startsWith("/oauth") || listOf("login", "signin", "sign-in", "connexion", "auth", "register", "signup", "callback", "password", "verify", "2fa", "mfa")
            .any { it in path }
    }

    fun close() {
        if (!started) return
        Platform.runLater { stage?.close(); stage = null }
    }

    fun shutdown() {
        if (started) runCatching { Platform.exit() }
    }

    private val script: String by lazy {
        fun res(p: String) = LoginWindow::class.java.getResourceAsStream(p)!!.use { it.readBytes() }
        fun b64(p: String) = Base64.getEncoder().encodeToString(res(p))
        val css = String(res("/login/style.css"))
            .replace("__F400__", b64("/fonts/Manrope-Regular.ttf"))
            .replace("__F700__", b64("/fonts/Manrope-Bold.ttf"))
            .replace("__F800__", b64("/fonts/Manrope-ExtraBold.ttf"))
        String(res("/login/inject.js")).replace("__CSS__", jsString(css))
    }

    private fun jsString(s: String) = buildString {
        append('"')
        for (c in s) when (c) {
            '\\' -> append("\\\\"); '"' -> append("\\\""); '\n' -> append("\\n"); '\r' -> {}
            else -> append(c)
        }
        append('"')
    }

    /** Sert com.mamusique.app://callback : remet l'URL à l'app et renvoie une page vide. */
    private object CallbackHandler : URLStreamHandler() {
        override fun openConnection(u: URL): URLConnection = object : URLConnection(u) {
            override fun connect() {}
            override fun getContentType() = "text/html"
            override fun getInputStream(): InputStream {
                onCallback?.invoke(u.toString())
                return ByteArrayInputStream("<html><body style='background:#0B1018'></body></html>".toByteArray())
            }
        }
    }
}
