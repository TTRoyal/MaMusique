package com.ttroyal.mamusique.auth

import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.system.Settings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import okhttp3.FormBody
import okhttp3.OkHttpClient
import java.awt.Desktop
import java.net.URI

/**
 * Connexion : ouvre la page SB'Music dans une fenêtre intégrée (ou le navigateur en secours),
 * puis échange le code reçu via com.mamusique.app://callback.
 */
class AuthManager(private val tokenStore: TokenStore, private val http: OkHttpClient) {
    // Gardés sur disque : si MaMusique était fermée, Windows la relance avec l'URL de retour.
    private var verifier: String?
        get() = Settings.get("oauth_verifier")
        set(v) = Settings.put("oauth_verifier", v)
    private var state: String?
        get() = Settings.get("oauth_state")
        set(v) = Settings.put("oauth_state", v)

    private val _loggingIn = MutableStateFlow(false)
    val loggingIn: StateFlow<Boolean> = _loggingIn.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    /** true tant que la fenêtre de connexion intégrée est ouverte. */
    private val _windowOpen = MutableStateFlow(false)
    val windowOpen: StateFlow<Boolean> = _windowOpen.asStateFlow()

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** Connexion dans la fenêtre intégrée ; bascule sur le navigateur si elle ne peut pas s'ouvrir. */
    fun startLogin() {
        val url = prepare() ?: return
        val ok = LoginWindow.open(
            url,
            callback = { cb -> _windowOpen.value = false; scope.launch { handleRedirect(cb) } },
            closed = { _windowOpen.value = false },
        )
        if (ok) _windowOpen.value = true else openBrowser(url)
    }

    /** Connexion dans le navigateur par défaut (retour via le protocole com.mamusique.app). */
    fun startBrowserLogin() {
        LoginWindow.close()
        openBrowser(prepare() ?: return)
    }

    private fun prepare(): String? {
        if (Config.CLIENT_ID.isBlank()) {
            _error.value = "Renseigne d'abord le client_id de ton app SB'Music."
            return null
        }
        _error.value = null
        val v = OAuth.randomString(48)
        val s = OAuth.randomString(16)
        verifier = v; state = s
        return OAuth.authorizeUri(v, s)
    }

    private fun openBrowser(url: String) {
        runCatching { Desktop.getDesktop().browse(URI(url)) }.onFailure {
            runCatching { ProcessBuilder("rundll32", "url.dll,FileProtocolHandler", url).start() }
                .onFailure { _error.value = "Impossible d'ouvrir le navigateur." }
        }
    }

    /** Appelé quand Windows rend la main avec com.mamusique.app://callback?… */
    suspend fun handleRedirect(url: String) {
        val p = OAuth.queryParams(url)
        val v = verifier
        val expectedState = state
        p["error"]?.let {
            _error.value = p["error_description"] ?: "Connexion refusée ($it)"
            return
        }
        val code = p["code"]
        if (code == null || v == null) {
            _error.value = "Réponse de connexion incomplète, réessaie."
            return
        }
        if (expectedState != null && p["state"] != expectedState) {
            _error.value = "Réponse de connexion invalide (state), réessaie."
            return
        }
        verifier = null; state = null
        _loggingIn.value = true
        try {
            val body = FormBody.Builder()
                .add("grant_type", "authorization_code")
                .add("code", code)
                .add("redirect_uri", Config.REDIRECT_URI)
                .add("client_id", Config.CLIENT_ID)
                .add("code_verifier", v)
                .build()
            val tokens = withContext(Dispatchers.IO) { OAuth.tokenRequest(http, body) }
            if (tokens === OAuth.REJECTED) _error.value = "SB'Music a refusé la connexion."
            else {
                tokenStore.save(tokens)
                Settings.put("granted_scopes", Config.SCOPES.joinToString(" "))
            }
        } catch (e: Exception) {
            _error.value = e.message ?: "Erreur réseau"
        } finally {
            _loggingIn.value = false
        }
    }

    fun logout() = tokenStore.save(null)

    fun requireCurrentScopes() {
        if (tokenStore.tokens.value != null && Settings.get("granted_scopes") != Config.SCOPES.joinToString(" ")) {
            _error.value = "MaMusique a besoin de nouvelles autorisations. Reconnecte-toi."
            logout()
        }
    }
}
