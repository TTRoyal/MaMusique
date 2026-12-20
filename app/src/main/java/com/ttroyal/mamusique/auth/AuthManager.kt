package com.ttroyal.mamusique.auth

import android.content.Context
import android.net.Uri
import androidx.browser.customtabs.CustomTabsIntent
import com.ttroyal.mamusique.Config
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import okhttp3.FormBody
import okhttp3.OkHttpClient

/** Gère le parcours de connexion : ouverture du navigateur puis échange du code. */
class AuthManager(
    context: Context,
    private val tokenStore: TokenStore,
    private val http: OkHttpClient,
) {
    // Le verifier doit survivre si Android tue l'app pendant qu'on est dans le navigateur.
    private val pending = context.getSharedPreferences("oauth_pending", Context.MODE_PRIVATE)
    private val authInfo = context.getSharedPreferences("auth_info", Context.MODE_PRIVATE)

    private val _loggingIn = MutableStateFlow(false)
    val loggingIn: StateFlow<Boolean> = _loggingIn.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    fun startLogin(context: Context) {
        if (Config.CLIENT_ID.isBlank()) {
            _error.value = "Le client_id SB'Music n'est pas configuré (sb.clientId dans local.properties)."
            return
        }
        _error.value = null
        val verifier = OAuth.randomString(48)
        val state = OAuth.randomString(16)
        pending.edit().putString("verifier", verifier).putString("state", state).apply()
        CustomTabsIntent.Builder().build().launchUrl(context, OAuth.authorizeUri(verifier, state))
    }

    /** Appelé par MainActivity quand le navigateur revient sur com.mamusique.app://callback. */
    suspend fun handleRedirect(uri: Uri) {
        val verifier = pending.getString("verifier", null)
        val expectedState = pending.getString("state", null)
        pending.edit().clear().apply()

        uri.getQueryParameter("error")?.let {
            _error.value = uri.getQueryParameter("error_description") ?: "Connexion refusée ($it)"
            return
        }
        val code = uri.getQueryParameter("code")
        if (code == null || verifier == null) {
            _error.value = "Réponse de connexion incomplète, réessaie."
            return
        }
        if (expectedState != null && uri.getQueryParameter("state") != expectedState) {
            _error.value = "Réponse de connexion invalide (state), réessaie."
            return
        }

        _loggingIn.value = true
        try {
            val body = FormBody.Builder()
                .add("grant_type", "authorization_code")
                .add("code", code)
                .add("redirect_uri", Config.REDIRECT_URI)
                .add("client_id", Config.CLIENT_ID)
                .add("code_verifier", verifier)
                .build()
            val tokens = withContext(Dispatchers.IO) { OAuth.tokenRequest(http, body) }
            if (tokens === OAuth.REJECTED) _error.value = "SB'Music a refusé la connexion."
            else {
                tokenStore.save(tokens)
                grantedScopes = Config.SCOPES.joinToString(" ")
            }
        } catch (e: Exception) {
            _error.value = e.message ?: "Erreur réseau"
        } finally {
            _loggingIn.value = false
        }
    }

    fun logout() = tokenStore.save(null)

    /** Scopes demandés lors de la dernière connexion. */
    private var grantedScopes: String?
        get() = authInfo.getString("granted_scopes", null)
        set(v) { authInfo.edit().putString("granted_scopes", v).apply() }

    /**
     * Si l'app demande de nouveaux scopes (ex. créer des playlists) depuis la dernière
     * connexion, le token actuel ne les a pas : on redemande la connexion une fois.
     */
    fun requireCurrentScopes() {
        if (tokenStore.tokens.value != null && grantedScopes != Config.SCOPES.joinToString(" ")) {
            _error.value = "MaMusique a besoin de nouvelles autorisations (playlists, recommandations). Reconnecte-toi."
            logout()
        }
    }
}
