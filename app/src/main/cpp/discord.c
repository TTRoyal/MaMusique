// Passerelle entre DiscordStatus.kt et le kit de Discord, qui n'a pas d'API Kotlin.
// Tout s'appelle depuis un seul fil, celui de DiscordStatus : pas de verrou ici.
#include <jni.h>
#include <string.h>
#include "cdiscord.h"

static Discord_Client client;
static bool started = false;

/** 0 : pas encore de réponse au dernier envoi, 1 : affiché, 2 : refusé. */
static int answer = 0;
/** Envoi dont on attend la réponse : celle d'un envoi plus ancien ne compte pas. */
static uintptr_t sent = 0;
static char error[200];
/** Dernier avertissement du kit, pour comprendre un refus. */
static char note[200];

/** Journal du kit, pour comprendre : le tout début, puis les dernières lignes. */
static char first[6000], last[12000];
static size_t first_n = 0, last_n = 0;

static void write_log(const char* s, size_t n) {
    if (n > 1000) n = 1000;
    if (first_n + n + 1 < sizeof first) {
        memcpy(first + first_n, s, n);
        first_n += n;
        first[first_n++] = '\n';
        return;
    }
    first_n = sizeof first; // plein : la suite va dans l'autre
    if (last_n + n + 1 > sizeof last) {
        memmove(last, last + sizeof last / 2, last_n - sizeof last / 2);
        last_n -= sizeof last / 2;
    }
    memcpy(last + last_n, s, n);
    last_n += n;
    last[last_n++] = '\n';
}

static void nothing(void* p) { (void)p; }

static void keep(char* to, size_t max, Discord_String s) {
    size_t n = s.size < max - 1 ? s.size : max - 1;
    if (s.ptr) memcpy(to, s.ptr, n); else n = 0;
    to[n] = 0;
}

static void on_log(Discord_String message, Discord_LoggingSeverity severity, void* data) {
    if (severity >= Discord_LoggingSeverity_Warning) keep(note, sizeof note, message);
    if (message.ptr) write_log((const char*)message.ptr, message.size);
    Discord_Free(message.ptr);
}

static void on_result(Discord_ClientResult* result, void* which) {
    if ((uintptr_t)which == sent) {
        answer = Discord_ClientResult_Successful(result) ? 1 : 2;
        if (answer == 1) write_log("> accepte", 9); else write_log("> refuse", 8);
        error[0] = 0;
        if (answer == 2) {
            Discord_String s = {0};
            Discord_ClientResult_ToString(result, &s);
            keep(error, sizeof error, s);
            Discord_Free(s.ptr);
        }
    }
    Discord_ClientResult_Drop(result);
}

JNIEXPORT void JNICALL Java_com_ttroyal_mamusique_discord_Kit_start(JNIEnv* env, jobject self, jlong app) {
    // Relancé après un refus : on repart d'une connexion neuve.
    if (started) {
        sent++;
        answer = 0;
        Discord_Client_Drop(&client);
    }
    memset(&client, 0, sizeof client);
    Discord_Client_Init(&client);
    Discord_Client_AddLogCallback(&client, on_log, nothing, NULL, Discord_LoggingSeverity_Verbose);
    Discord_Client_SetApplicationId(&client, (uint64_t)app);
    started = true;
}

enum { TITLE, ARTIST, COVER, ALBUM, LOGO, LISTEN, PROJECT, TEXTS };

static void button(Discord_Activity* a, const char* label, Discord_String url) {
    if (!url.ptr) return;
    Discord_ActivityButton b;
    Discord_ActivityButton_Init(&b);
    Discord_ActivityButton_SetLabel(&b, (Discord_String){(uint8_t*)label, strlen(label)});
    Discord_ActivityButton_SetUrl(&b, url);
    Discord_Activity_AddButton(a, &b);
    Discord_ActivityButton_Drop(&b);
}

/** Carte réduite au titre et à l'artiste si [simple], pour un essai.
 *  [texts] en UTF-8, dans l'ordre de l'énumération ; null pour ce qui manque. [end] à 0 : pas de fin. */
JNIEXPORT void JNICALL Java_com_ttroyal_mamusique_discord_Kit_show(JNIEnv* env, jobject self, jobjectArray texts, jlong start, jlong end, jboolean simple) {
    if (!started) return;
    jbyteArray arrays[TEXTS];
    Discord_String s[TEXTS];
    for (int i = 0; i < TEXTS; i++) {
        arrays[i] = (*env)->GetObjectArrayElement(env, texts, i);
        s[i] = (Discord_String){0};
        if (!arrays[i]) continue;
        s[i].ptr = (uint8_t*)(*env)->GetByteArrayElements(env, arrays[i], NULL);
        s[i].size = (size_t)(*env)->GetArrayLength(env, arrays[i]);
    }
#define OPT(i) (s[i].ptr ? &s[i] : NULL)

    static const char name[] = "MaMusique";
    Discord_String app = {(uint8_t*)name, sizeof name - 1};
    Discord_Activity a;
    Discord_Activity_Init(&a);
    Discord_Activity_SetName(&a, app);
    Discord_Activity_SetType(&a, simple ? Discord_ActivityTypes_Playing : Discord_ActivityTypes_Listening);
    // Le titre, et pas « MaMusique », dans la liste d'amis.
    Discord_StatusDisplayTypes shown = Discord_StatusDisplayTypes_Details;
    if (!simple) Discord_Activity_SetStatusDisplayType(&a, &shown);
    Discord_Activity_SetDetails(&a, OPT(TITLE));
    Discord_Activity_SetState(&a, OPT(ARTIST));

    Discord_ActivityTimestamps t;
    Discord_ActivityTimestamps_Init(&t);
    Discord_ActivityTimestamps_SetStart(&t, (uint64_t)start);
    if (end > 0) Discord_ActivityTimestamps_SetEnd(&t, (uint64_t)end);
    if (!simple) Discord_Activity_SetTimestamps(&a, &t);
    Discord_ActivityTimestamps_Drop(&t);

    // Sans pochette utilisable, Discord montre l'icône de l'application.
    if (s[COVER].ptr) {
        Discord_ActivityAssets p;
        Discord_ActivityAssets_Init(&p);
        Discord_ActivityAssets_SetLargeImage(&p, &s[COVER]);
        Discord_ActivityAssets_SetLargeText(&p, OPT(ALBUM));
        Discord_ActivityAssets_SetSmallImage(&p, OPT(LOGO));
        Discord_ActivityAssets_SetSmallText(&p, &app);
        Discord_Activity_SetAssets(&a, &p);
        Discord_ActivityAssets_Drop(&p);
    }
    button(&a, "Écouter ce titre", s[LISTEN]);
    button(&a, "Découvrir MaMusique", s[PROJECT]);

    write_log("> envoi", 7);
    answer = 0;
    sent++;
    Discord_Client_UpdateRichPresence(&client, &a, on_result, nothing, (void*)sent);
    Discord_Activity_Drop(&a);
    for (int i = 0; i < TEXTS; i++) {
        if (!arrays[i]) continue;
        (*env)->ReleaseByteArrayElements(env, arrays[i], (jbyte*)s[i].ptr, JNI_ABORT);
        (*env)->DeleteLocalRef(env, arrays[i]);
    }
}

JNIEXPORT void JNICALL Java_com_ttroyal_mamusique_discord_Kit_clear(JNIEnv* env, jobject self) {
    if (!started) return;
    answer = 0;
    sent++;
    Discord_Client_ClearRichPresence(&client);
}

/** Le kit ne travaille que pendant cet appel : à refaire souvent. Rend [answer]. */
JNIEXPORT jint JNICALL Java_com_ttroyal_mamusique_discord_Kit_pump(JNIEnv* env, jobject self) {
    if (started) Discord_RunCallbacks();
    return answer;
}

/** Le refus, puis le dernier avertissement. */
JNIEXPORT jstring JNICALL Java_com_ttroyal_mamusique_discord_Kit_error(JNIEnv* env, jobject self) {
    // NewStringUTF n'accepte pas tout l'UTF-8 : on ne garde que l'ASCII.
    char out[sizeof error + sizeof note + 3];
    size_t n = 0;
    for (const char* c = error; *c; c++) if (*c >= 32 && *c < 127) out[n++] = *c;
    if (n && note[0]) { out[n++] = ' '; out[n++] = '/'; out[n++] = ' '; }
    for (const char* c = note; *c; c++) if (*c >= 32 && *c < 127) out[n++] = *c;
    out[n] = 0;
    return (*env)->NewStringUTF(env, out);
}

/** Le journal, en octets : son texte n'est pas toujours de l'UTF-8 entier. */
JNIEXPORT jbyteArray JNICALL Java_com_ttroyal_mamusique_discord_Kit_log(JNIEnv* env, jobject self) {
    size_t a = 0;
    // [first_n] passe à la taille entière une fois plein : on s'arrête au dernier texte écrit.
    while (a < sizeof first && first[a]) a++;
    jbyteArray out = (*env)->NewByteArray(env, (jsize)(a + last_n));
    if (!out) return NULL;
    (*env)->SetByteArrayRegion(env, out, 0, (jsize)a, (const jbyte*)first);
    (*env)->SetByteArrayRegion(env, out, (jsize)a, (jsize)last_n, (const jbyte*)last);
    return out;
}
