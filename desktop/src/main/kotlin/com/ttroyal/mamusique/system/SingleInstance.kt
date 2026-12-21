package com.ttroyal.mamusique.system

import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import kotlin.concurrent.thread

/**
 * Une seule fenêtre MaMusique : quand Windows relance MaMusique.exe avec l'URL de retour
 * de connexion (com.mamusique.app://callback?code=…), la nouvelle instance transmet l'URL
 * à celle déjà ouverte puis se ferme.
 */
object SingleInstance {
    private val portFile get() = File(AppDirs.data, "instance.port")
    private var server: ServerSocket? = null

    /** Envoie [message] à l'instance déjà ouverte. Renvoie true si elle l'a reçu. */
    fun sendToRunning(message: String): Boolean = runCatching {
        val port = portFile.readText().trim().toInt()
        Socket(InetAddress.getLoopbackAddress(), port).use { s ->
            s.soTimeout = 2000
            s.getOutputStream().write((message + "\n").toByteArray(Charsets.UTF_8))
            s.getOutputStream().flush()
            s.getInputStream().read() == 'k'.code
        }
    }.getOrDefault(false)

    /** Écoute les messages des instances suivantes (URL de connexion ou « focus »). */
    fun listen(onMessage: (String) -> Unit) {
        val ss = ServerSocket(0, 5, InetAddress.getLoopbackAddress())
        server = ss
        portFile.writeText(ss.localPort.toString())
        thread(isDaemon = true, name = "single-instance") {
            while (!ss.isClosed) {
                runCatching {
                    ss.accept().use { c ->
                        val line = c.getInputStream().bufferedReader(Charsets.UTF_8).readLine().orEmpty()
                        c.getOutputStream().write('k'.code)
                        c.getOutputStream().flush()
                        onMessage(line)
                    }
                }
            }
        }
    }
}
