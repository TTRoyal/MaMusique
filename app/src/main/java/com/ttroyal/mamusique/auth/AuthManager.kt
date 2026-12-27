package com.ttroyal.mamusique.auth

import android.app.Activity
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.RemoteViews
import androidx.browser.customtabs.CustomTabsIntent
import com.ttroyal.mamusique.Config
import com.ttroyal.mamusique.MainActivity
import com.ttroyal.mamusique.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import okhttp3.FormBody
import okhttp3.OkHttpClient

/** Façons d'ouvrir la session SB'Music proposées sur l'écran de connexion. */
enum class LoginProvider(val idp: String?) { GOOGLE("google"), DISCORD("discord"), EMAIL(null) }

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

    /**
     * Ouvre le fournisseur choisi dans un onglet du navigateur. SB'Music ramène ensuite sur son
     * propre site, sans adresse de retour possible : l'autorisation se demande dans un second temps,
     * au retour dans l'app ([resumeLogin]).
     */
    fun startLogin(activity: Activity, provider: LoginProvider) {
        if (Config.CLIENT_ID.isBlank()) {
            _error.value = "Le client_id SB'Music n'est pas configuré (sb.clientId dans local.properties)."
            return
        }
        _error.value = null
        // Session déjà ouverte dans ce navigateur : droit à l'autorisation.
        if (authInfo.getBoolean(SB_SESSION, false)) return authorize(activity)
        pending.edit().clear().putLong(PROVIDER_OPENED_AT, System.currentTimeMillis()).apply()
        val url = Uri.parse(Config.PROVIDER_LOGIN_URL).buildUpon()
            .apply { provider.idp?.let { appendQueryParameter("idp", it) } }
            .build()
        openTab(activity, url, activity.getString(R.string.login_continue))
    }

    /** Onglet du navigateur, avec sous la page une barre qui ramène l'app devant, ce qui ferme l'onglet. */
    private fun openTab(activity: Activity, url: Uri, label: String) {
        val back = PendingIntent.getActivity(
            activity, 0,
            Intent(activity, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE,
        )
        CustomTabsIntent.Builder()
            .setSecondaryToolbarViews(
                RemoteViews(activity.packageName, R.layout.login_continue_bar).apply { setTextViewText(R.id.login_continue, label) },
                intArrayOf(R.id.login_continue),
                back,
            )
            .build()
            .launchUrl(activity, url)
    }

    /** Appelé quand l'app revient à l'écran : si l'onglet du fournisseur était ouvert, on enchaîne. */
    fun resumeLogin(activity: Activity) {
        val openedAt = pending.getLong(PROVIDER_OPENED_AT, 0)
        if (openedAt == 0L) return
        pending.edit().remove(PROVIDER_OPENED_AT).apply()
        // Connexion abandonnée depuis longtemps : ne pas rouvrir le navigateur au lancement de l'app.
        if (tokenStore.tokens.value == null && System.currentTimeMillis() - openedAt < PROVIDER_TIMEOUT_MS) authorize(activity)
    }

    private fun authorize(activity: Activity) {
        // Remis si la connexion aboutit ; sinon l'essai suivant repasse par le fournisseur.
        authInfo.edit().putBoolean(SB_SESSION, false).apply()
        val verifier = OAuth.randomString(48)
        val state = OAuth.randomString(16)
        pending.edit().putString("verifier", verifier).putString("state", state).apply()
        CustomTabsIntent.Builder().build().launchUrl(activity, OAuth.authorizeUri(verifier, state))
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
                authInfo.edit().putBoolean(SB_SESSION, true).apply()
                grantedScopes = Config.SCOPES.joinToString(" ")
            }
        } catch (e: Exception) {
            _error.value = e.message ?: "Erreur réseau"
        } finally {
            _loggingIn.value = false
        }
    }

    /**
     * Déconnexion demandée : annule l'accès de MaMusique, puis ferme la session du compte SB.
     * Elle est dans le navigateur, dont l'app ne peut pas effacer les cookies : il faut y ouvrir la page.
     */
    fun logout(activity: Activity) {
        val old = tokenStore.tokens.value
        authInfo.edit().putBoolean(SB_SESSION, false).apply()
        pending.edit().clear().apply()
        tokenStore.save(null)
        // Sans réseau, tant pis : les jetons sont déjà effacés d'ici.
        listOfNotNull(old?.refreshToken, old?.accessToken).forEach { OAuth.revoke(http, it) }
        try {
            openTab(activity, Uri.parse(Config.SIGN_OUT_URL), activity.getString(R.string.logout_back))
        } catch (e: ActivityNotFoundException) {
            _error.value = "Aucun navigateur trouvé : la session du compte SB est restée ouverte."
        }
    }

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
            tokenStore.save(null)
        }
    }

    private companion object {
        const val SB_SESSION = "sb_session"
        const val PROVIDER_OPENED_AT = "provider_opened_at"
        const val PROVIDER_TIMEOUT_MS = 10 * 60_000L
    }
}
