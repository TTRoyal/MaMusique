package com.ttroyal.mamusique.playlists

import android.content.ContentResolver
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.media.ExifInterface
import android.net.Uri
import androidx.compose.ui.graphics.asAndroidPath
import androidx.compose.ui.graphics.vector.PathParser
import androidx.core.graphics.ColorUtils
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.asImage
import coil3.decode.DataSource
import coil3.fetch.Fetcher
import coil3.fetch.ImageFetchResult
import coil3.request.ImageRequest
import coil3.request.Options
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.size.Precision
import coil3.size.pxOrElse
import coil3.toBitmap
import com.ttroyal.mamusique.MaMusiqueApp
import com.ttroyal.mamusique.onair.isRadioId
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

/** Motif d'une cover dessinée (repère 200 × 200) : formes claire et foncée. */
class Motif(val key: String, val label: String, val light: String, val dark: String)

/** Icône au trait (repère 24 × 24). */
class CoverIcon(val key: String, val label: String, val path: String)

/**
 * Covers fabriquées par l'app, désignées par une adresse comme les autres images :
 * - `drawn:<motif>:<icône>:<#RRGGBB>` : dessinée ; icône vide : le motif seul ;
 * - `cover:<version>:<id de la playlist>` : photo, gardée ici ou sur le serveur ;
 * - `mosaic:<4 adresses séparées par des retours à la ligne>` ;
 * - `logo:<adresse>` : logo d'une radio, posé proprement sur un carré.
 */
object PlaylistCovers {
    /** Mêmes tracés que sur PC. */
    val MOTIFS = listOf(
        Motif("uni", "Uni", "", ""),
        Motif("vagues", "Vagues", "M0 120C40 90 70 90 100 115S165 145 200 110V200H0z", "M0 160C35 135 70 140 105 160S170 180 200 155V200H0z"),
        Motif("disque", "Disque", "M100 -10a110 110 0 1 0 0 220 110 110 0 0 0 0-220zM100 20a80 80 0 1 1 0 160 80 80 0 0 1 0-160z", "M100 42a58 58 0 1 0 0 116 58 58 0 0 0 0-116z"),
        Motif("bandes", "Bandes", "M-20 110L110 -20H160L-20 160z", "M40 200L200 40V90L90 200z"),
    )
    /** Motifs des styles de la page Recherche, absents de l'éditeur. */
    private val EXTRA = listOf(
        Motif("barres", "", "M20 200V120H52V200zM116 200V60H148V200z", "M68 200V90H100V200zM164 200V100H196V200z"),
        Motif("sommets", "", "M0 200L70 70L140 200z", "M80 200L145 100L210 200z"),
        Motif("damier", "", "M0 0H100V100H0zM100 100H200V200H100z", "M100 50a50 50 0 1 0 0 100a50 50 0 0 0 0-100z"),
    )
    val ICONS = listOf(
        CoverIcon("note", "Note", "M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM21 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"),
        CoverIcon("route", "Voiture", "M3 17v-5l2-6h14l2 6v5zM3 12h18M5 17v2M19 17v2M7 14.5h.01M17 14.5h.01"),
        CoverIcon("coeur", "Cœur", "M12 21s-7-4.5-9.5-9A5.5 5.5 0 0 1 12 6a5.5 5.5 0 0 1 9.5 6C19 16.5 12 21 12 21z"),
        CoverIcon("eclair", "Éclair", "M13 2L4 14h7l-1 8 9-12h-7z"),
        CoverIcon("lune", "Lune", "M20 14A8.5 8.5 0 1 1 10 4a7 7 0 0 0 10 10z"),
        CoverIcon("soleil", "Soleil", "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M19 5l-1.5 1.5M6.5 17.5L5 19"),
        CoverIcon("sport", "Haltère", "M6 7v10M3 9v6M18 7v10M21 9v6M6 12h12"),
        CoverIcon("casque", "Casque", "M4 15v-3a8 8 0 0 1 16 0v3M4 14h3v6H4zM17 14h3v6h-3z"),
    )

    /** Ce que Coil reçoit pour une de ces adresses (une chaîne serait lue comme une adresse web). */
    data class Own(val url: String)

    fun isOwn(url: String) = url.startsWith("drawn:") || url.startsWith("cover:") || url.startsWith("mosaic:") || url.startsWith("logo:")

    /** Image à montrer pour ce titre : le logo d'une radio est rarement une vraie pochette. */
    fun shown(id: String?, url: String?): String? = if (isRadioId(id) && url?.startsWith("http") == true) "logo:$url" else url
    fun data(url: String): Any = if (isOwn(url)) Own(url) else url

    private const val MAX = 640

    class Factory : Fetcher.Factory<Own> {
        override fun create(data: Own, options: Options, imageLoader: ImageLoader): Fetcher = Fetcher {
            val side = options.size.width.pxOrElse { MAX }.coerceIn(48, MAX)
            val b = bitmap(options.context, data.url, side) ?: throw IOException("cover indisponible")
            ImageFetchResult(b.asImage(), isSampled = side < MAX && !data.url.startsWith("cover:"), dataSource = DataSource.DISK)
        }
    }

    /** L'image d'une de ces adresses, carrée ; null si elle n'est pas disponible maintenant. */
    suspend fun bitmap(context: Context, url: String, side: Int): Bitmap? = when {
        url.startsWith("drawn:") -> draw(url, side)
        url.startsWith("mosaic:") -> mosaic(context, url.removePrefix("mosaic:").split("\n"), side)
        url.startsWith("logo:") -> logo(context, url.removePrefix("logo:"), side)
        else -> {
            val (version, id) = url.removePrefix("cover:").split(":", limit = 2)
            PlaylistStyles.photo(id, version.toLong(), MaMusiqueApp.instance.server)?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
        }
    }

    private val paths = ConcurrentHashMap<String, Path>()
    private fun path(d: String) = paths.getOrPut(d) { PathParser().parsePathString(d).toPath().asAndroidPath() }

    fun iconPath(key: String): Path = path((ICONS.firstOrNull { it.key == key } ?: ICONS[0]).path)

    private fun draw(url: String, side: Int): Bitmap {
        val (_, motif, icon, color) = url.split(":", limit = 4)
        val base = PlaylistColors.parse(color) ?: PlaylistColors.ALL[0].second
        val out = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        canvas.drawColor(base)
        canvas.scale(side / 200f, side / 200f)
        val shapes = (MOTIFS + EXTRA).firstOrNull { it.key == motif } ?: MOTIFS[0]
        val fill = Paint(Paint.ANTI_ALIAS_FLAG)
        for ((d, dark) in listOf(shapes.light to 0.22f, shapes.dark to 0.42f)) {
            if (d.isEmpty()) continue
            fill.color = ColorUtils.blendARGB(base, PlaylistColors.DARK, dark)
            canvas.drawPath(Path(path(d)).apply { fillType = Path.FillType.EVEN_ODD }, fill)
        }
        if (icon.isNotEmpty()) {
            canvas.translate(58f, 58f)
            canvas.scale(3.5f, 3.5f)
            canvas.drawPath(iconPath(icon), Paint(Paint.ANTI_ALIAS_FLAG).apply {
                this.color = 0xFFFFFFFF.toInt()
                style = Paint.Style.STROKE
                strokeWidth = 1.9f
                strokeCap = Paint.Cap.ROUND
                strokeJoin = Paint.Join.ROUND
            })
        }
        return out
    }

    /** Une image ordinaire ou une de celles-ci, lisible pixel par pixel. */
    suspend fun load(context: Context, url: String, side: Int): Bitmap? {
        val request = ImageRequest.Builder(context).data(data(url)).allowHardware(false).size(side).build()
        return (SingletonImageLoader.get(context).execute(request) as? SuccessResult)?.image?.toBitmap()
    }

    private suspend fun mosaic(context: Context, urls: List<String>, side: Int): Bitmap? {
        val images = urls.map { load(context, it, side / 2) ?: return null }
        val out = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        val h = side / 2f
        images.forEachIndexed { i, b ->
            val x = (i % 2) * h
            val y = (i / 2) * h
            canvas.drawBitmap(b, square(b), RectF(x, y, x + h, y + h), Paint(Paint.FILTER_BITMAP_FLAG))
        }
        return out
    }

    /**
     * Grand et carré, le logo remplit la case ; sinon il reste net, au centre d'un fond assorti.
     * Trop petit : rien, une icône le remplace. Comme `logo` dans pc/src/images.rs.
     */
    private suspend fun logo(context: Context, url: String, side: Int): Bitmap? {
        val request = ImageRequest.Builder(context).data(url).allowHardware(false).size(1024).precision(Precision.INEXACT).build()
        val b = (SingletonImageLoader.get(context).execute(request) as? SuccessResult)?.image?.toBitmap() ?: return null
        val small = minOf(b.width, b.height)
        val big = maxOf(b.width, b.height)
        val corners = listOf(b.getPixel(0, 0), b.getPixel(b.width - 1, 0), b.getPixel(0, b.height - 1), b.getPixel(b.width - 1, b.height - 1))
        val opaque = corners.all { Color.alpha(it) >= 250 }
        val full = opaque && big * 4 < small * 5 && small * 2 >= side
        val part = if (full) 1f else minOf(0.68f, big * 2.5f / side)
        if (!full && (big < 32 || part < 0.25f)) return null
        val out = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        canvas.drawColor(
            if (opaque) Color.rgb(corners.sumOf { Color.red(it) } / 4, corners.sumOf { Color.green(it) } / 4, corners.sumOf { Color.blue(it) } / 4)
            // Un logo clair ne se verrait pas sur un fond clair.
            else if (isLight(b)) 0xFF1B2130.toInt() else 0xFFF4F6FA.toInt(),
        )
        val scale = if (full) side.toFloat() / small else part * side / big
        val w = b.width * scale
        val h = b.height * scale
        canvas.drawBitmap(b, null, RectF((side - w) / 2, (side - h) / 2, (side + w) / 2, (side + h) / 2), Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
        return out
    }

    private fun isLight(b: Bitmap): Boolean {
        val px = IntArray(b.width * b.height)
        b.getPixels(px, 0, b.width, 0, 0, b.width, b.height)
        var sum = 0.0
        var n = 0
        for (p in px) if (Color.alpha(p) > 128) {
            sum += 0.299 * Color.red(p) + 0.587 * Color.green(p) + 0.114 * Color.blue(p)
            n++
        }
        return n > 0 && sum / n > 200
    }

    private fun square(b: Bitmap): Rect {
        val s = minOf(b.width, b.height)
        val x = (b.width - s) / 2
        val y = (b.height - s) / 2
        return Rect(x, y, x + s, y + s)
    }

    private val tones = ConcurrentHashMap<String, Int>()
    fun knownTone(url: String): Int? = tones[url]

    /** Couleur dominante de cette cover. */
    suspend fun tone(context: Context, url: String): Int? = tones[url] ?: load(context, url, 96)?.let { b ->
        val px = IntArray(b.width * b.height)
        b.getPixels(px, 0, b.width, 0, 0, b.width, b.height)
        PlaylistColors.dominant(px).also { tones[url] = it }
    }

    /* ---------- Photo choisie ---------- */

    /** Côté de la photo envoyée, et taille maximale acceptée par le serveur. */
    private const val SIDE = 512
    private const val MAX_BYTES = 100 * 1024

    /** Recadre l'image en carré et l'allège, en tenant compte de l'orientation de la photo. */
    fun preparePhoto(resolver: ContentResolver, uri: Uri): ByteArray = squareJpeg(resolver, uri, SIDE, MAX_BYTES)

    /** Image recadrée en carré de [side] pixels, en JPEG de [max] octets au plus. */
    fun squareJpeg(resolver: ContentResolver, uri: Uri, side: Int, max: Int): ByteArray {
        fun open() = resolver.openInputStream(uri) ?: throw IOException("Cette image ne peut pas être lue.")
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        open().use { BitmapFactory.decodeStream(it, null, bounds) }
        var sample = 1
        while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= side) sample *= 2
        val photo = open().use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = sample }) }
            ?: throw IOException("Cette image ne peut pas être lue.")
        val turn = runCatching { open().use { ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL) } }
            .getOrDefault(ExifInterface.ORIENTATION_NORMAL)

        val out = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        // Une image transparente est posée sur le fond de l'app.
        canvas.drawColor(PlaylistColors.DARK)
        val c = side / 2f
        canvas.concat(Matrix().apply {
            when (turn) {
                ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> setScale(-1f, 1f, c, c)
                ExifInterface.ORIENTATION_ROTATE_180 -> setRotate(180f, c, c)
                ExifInterface.ORIENTATION_FLIP_VERTICAL -> setScale(1f, -1f, c, c)
                ExifInterface.ORIENTATION_TRANSPOSE -> { setRotate(90f, c, c); preScale(1f, -1f, c, c) }
                ExifInterface.ORIENTATION_ROTATE_90 -> setRotate(90f, c, c)
                ExifInterface.ORIENTATION_TRANSVERSE -> { setRotate(270f, c, c); preScale(1f, -1f, c, c) }
                ExifInterface.ORIENTATION_ROTATE_270 -> setRotate(270f, c, c)
            }
        })
        canvas.drawBitmap(photo, square(photo), RectF(0f, 0f, side.toFloat(), side.toFloat()), Paint(Paint.FILTER_BITMAP_FLAG))
        for (quality in intArrayOf(86, 78, 68, 55, 40, 25, 10)) {
            val jpeg = ByteArrayOutputStream().also { out.compress(Bitmap.CompressFormat.JPEG, quality, it) }.toByteArray()
            if (jpeg.size <= max) return jpeg
        }
        throw IOException("Cette image reste trop lourde.")
    }
}
