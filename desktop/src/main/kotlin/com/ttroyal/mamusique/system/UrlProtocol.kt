package com.ttroyal.mamusique.system

import com.ttroyal.mamusique.Config

/**
 * Associe com.mamusique.app:// à MaMusique.exe dans le registre de l'utilisateur (HKCU,
 * sans droits admin), pour que le navigateur rende la main à l'app après la connexion.
 * Refait à chaque lancement : le chemin de l'exe peut changer après une mise à jour.
 */
object UrlProtocol {
    fun register() {
        if (!AppDirs.windows) return
        val exe = System.getProperty("jpackage.app-path") ?: return // lancé hors installeur (dev)
        val key = "HKCU\\Software\\Classes\\${Config.REDIRECT_SCHEME}"
        fun reg(vararg args: String) = runCatching {
            ProcessBuilder(listOf("reg", "add") + args.toList() + "/f").redirectErrorStream(true).start().waitFor()
        }
        reg(key, "/ve", "/d", "URL:MaMusique")
        reg(key, "/v", "URL Protocol", "/d", "")
        reg("$key\\DefaultIcon", "/ve", "/d", "\"$exe\",0")
        reg("$key\\shell\\open\\command", "/ve", "/d", "\"$exe\" \"%1\"")
    }
}
