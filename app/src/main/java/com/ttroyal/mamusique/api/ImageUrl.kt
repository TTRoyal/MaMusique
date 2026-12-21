package com.ttroyal.mamusique.api

/**
 * La doc SB'Music ne donne qu'un champ `thumbnail`, souvent petit. Pour les grands
 * affichages (lecteur, en-tête d'album), on tente une version haute résolution en
 * réécrivant les motifs de taille connus des CDN d'images. Si l'URL réécrite échoue,
 * l'affichage retombe sur l'URL d'origine (voir Artwork).
 */
object ImageUrl {
    private const val BIG = 1200

    fun hiRes(url: String?): String? {
        if (url.isNullOrBlank()) return url
        var u = url
        // Google (lh3.googleusercontent.com, yt3.ggpht.com) : =w120-h120-l90-rj, =s120
        u = u.replace(Regex("=w\\d+-h\\d+"), "=w$BIG-h$BIG")
            .replace(Regex("=s\\d+(?=-|$)"), "=s$BIG")
        // YouTube : default / mqdefault / hqdefault / sddefault -> maxresdefault
        u = u.replace(Regex("/(default|mqdefault|hqdefault|sddefault)(\\.jpg|\\.webp)"), "/maxresdefault$2")
        // Spotify (i.scdn.co) : 64 px / 300 px -> 640 px
        u = u.replace("ab67616d00004851", "ab67616d0000b273")
            .replace("ab67616d00001e02", "ab67616d0000b273")
        // Deezer, iTunes, etc. : 56x56, 100x100bb, 250x250-000000-80-0-0
        u = u.replace(Regex("(?<=[/_-])(\\d{2,3})x(\\d{2,3})(?=[^/]*$)")) { m ->
            if (m.groupValues[1] == m.groupValues[2]) "${BIG}x$BIG" else m.value
        }
        // Paramètres de taille : ?size=, &w=, &width=, &h=, &height=
        u = u.replace(Regex("([?&](?:size|w|width|h|height|s)=)\\d{1,3}(?=&|$)"), "$1$BIG")
        return u
    }
}
