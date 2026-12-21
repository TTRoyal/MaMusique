package com.ttroyal.mamusique.system

import com.sun.jna.platform.win32.Advapi32Util
import com.sun.jna.platform.win32.WinReg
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
        runCatching {
            val root = WinReg.HKEY_CURRENT_USER
            val key = "Software\\Classes\\${Config.REDIRECT_SCHEME}"
            fun set(path: String, name: String, value: String) {
                if (!Advapi32Util.registryKeyExists(root, path)) Advapi32Util.registryCreateKey(root, path)
                Advapi32Util.registrySetStringValue(root, path, name, value)
            }
            set(key, "", "URL:MaMusique")
            set(key, "URL Protocol", "")
            set("$key\\DefaultIcon", "", "\"$exe\",0")
            set("$key\\shell\\open\\command", "", "\"$exe\" \"%1\"")
        }
    }
}
