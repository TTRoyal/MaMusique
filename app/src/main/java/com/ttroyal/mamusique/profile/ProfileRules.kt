package com.ttroyal.mamusique.profile

// Ce que le profil accepte, avec les mêmes règles que pc/src/profile.rs et web/public/js/shared.js.

const val PROFILE_NAME_MAX = 30
private val PHOTO = Regex("(/9j/[A-Za-z0-9+/]+={0,2})?")
private val COLOR = Regex("(#[0-9A-F]{6})?")

/** Espaces en trop et caractères de contrôle retirés. */
fun cleanProfileName(s: String): String {
    val one = s.replace(Regex("[\\p{Cntrl}\\s]+"), " ").trim()
    return if (one.codePointCount(0, one.length) <= PROFILE_NAME_MAX) one else one.substring(0, one.offsetByCodePoints(0, PROFILE_NAME_MAX)).trim()
}

fun isProfilePhoto(s: String) = s.length <= 7200 && PHOTO.matches(s)
fun isProfileColor(s: String) = COLOR.matches(s)
