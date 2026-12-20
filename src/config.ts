/**
 * Configuration de l'API SB'Music.
 * Doc : https://dev.sb-music.com/docs
 */
export const SB_API_BASE = 'https://sb-music.com/api/v1';

export const SB_DISCOVERY = {
  authorizationEndpoint: 'https://sb-music.com/oauth/authorize',
  tokenEndpoint: 'https://sb-music.com/oauth/token',
};

/** client_id de l'app créée sur https://dev.sb-music.com/dashboard */
export const SB_CLIENT_ID = process.env.EXPO_PUBLIC_SB_CLIENT_ID ?? '';

/** Scopes demandés à la connexion. */
export const SB_SCOPES = [
  'user-read-profile',
  'user-library-read',
  'user-library-modify',
  'playlist-read-private',
  'user-read-recently-played',
  'streaming',
];
