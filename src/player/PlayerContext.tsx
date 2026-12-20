import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import { AudioPlayer, createAudioPlayer, setAudioModeAsync, useAudioPlayerStatus } from 'expo-audio';
import { Track, streamUrl } from '../api/sb';
import { getValidAccessToken } from '../auth/tokenStore';

type PlayerState = {
  player: AudioPlayer;
  queue: Track[];
  index: number;
  current: Track | null;
  error: string | null;
  /** Lance la lecture d'une liste à partir de `startIndex`. */
  playQueue: (tracks: Track[], startIndex?: number) => void;
  toggle: () => void;
  next: () => void;
  previous: () => void;
  seek: (seconds: number) => void;
};

const PlayerContext = createContext<PlayerState | null>(null);

export function PlayerProvider({ children }: { children: React.ReactNode }) {
  const player = useMemo(() => createAudioPlayer(null, { updateInterval: 500 }), []);
  const status = useAudioPlayerStatus(player);
  const [queue, setQueue] = useState<Track[]>([]);
  const [index, setIndex] = useState(-1);
  const [error, setError] = useState<string | null>(null);
  const loadId = useRef(0);
  // Incrémenté à chaque playQueue pour relancer même si la piste est identique.
  const [nonce, setNonce] = useState(0);

  useEffect(() => {
    setAudioModeAsync({ playsInSilentMode: true, shouldPlayInBackground: true }).catch(() => {});
    return () => player.remove();
  }, [player]);

  const current = index >= 0 ? (queue[index] ?? null) : null;

  // Charge le flux quand la piste courante change.
  useEffect(() => {
    if (!current) return;
    const id = ++loadId.current;
    setError(null);
    (async () => {
      const token = await getValidAccessToken();
      if (id !== loadId.current) return;
      if (!token) {
        setError('Session expirée, reconnecte-toi.');
        return;
      }
      player.replace({ uri: streamUrl(current.id), headers: { Authorization: `Bearer ${token}` } });
      player.play();
      try {
        player.setActiveForLockScreen(true, {
          title: current.title,
          artist: current.artist,
          albumTitle: current.album,
          artworkUrl: current.thumbnail,
        });
      } catch {
        // Contrôles écran verrouillé non disponibles (ex. Expo Go)
      }
    })();
  }, [current, nonce, player]);

  const next = useCallback(() => {
    setIndex((i) => (i + 1 < queue.length ? i + 1 : i));
  }, [queue.length]);

  const previous = useCallback(() => {
    if (player.currentTime > 3) {
      player.seekTo(0);
      return;
    }
    setIndex((i) => (i > 0 ? i - 1 : i));
  }, [player]);

  // Enchaîne automatiquement sur la piste suivante.
  useEffect(() => {
    if (status.didJustFinish && index + 1 < queue.length) setIndex(index + 1);
  }, [status.didJustFinish, index, queue.length]);

  const playQueue = useCallback((tracks: Track[], startIndex = 0) => {
    setQueue(tracks);
    setIndex(startIndex);
    setNonce((n) => n + 1);
  }, []);

  const toggle = useCallback(() => {
    if (status.playing) player.pause();
    else player.play();
  }, [player, status.playing]);

  const seek = useCallback((s: number) => void player.seekTo(s), [player]);

  return (
    <PlayerContext.Provider
      value={{ player, queue, index, current, error, playQueue, toggle, next, previous, seek }}
    >
      {children}
    </PlayerContext.Provider>
  );
}

export function usePlayer() {
  const ctx = useContext(PlayerContext);
  if (!ctx) throw new Error('usePlayer doit être utilisé dans <PlayerProvider>');
  return ctx;
}
