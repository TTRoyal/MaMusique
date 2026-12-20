import * as SecureStore from 'expo-secure-store';
import { refreshAsync } from 'expo-auth-session';
import { SB_CLIENT_ID, SB_DISCOVERY } from '../config';

const KEY = 'sb_tokens';

export type Tokens = {
  accessToken: string;
  refreshToken?: string;
  /** Expiration en ms (epoch). */
  expiresAt: number;
};

let current: Tokens | null = null;
let refreshing: Promise<Tokens | null> | null = null;
const listeners = new Set<(t: Tokens | null) => void>();

export function subscribe(fn: (t: Tokens | null) => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

function emit() {
  listeners.forEach((fn) => fn(current));
}

export async function loadTokens(): Promise<Tokens | null> {
  const raw = await SecureStore.getItemAsync(KEY);
  current = raw ? (JSON.parse(raw) as Tokens) : null;
  emit();
  return current;
}

export async function saveTokens(t: Tokens | null) {
  current = t;
  if (t) await SecureStore.setItemAsync(KEY, JSON.stringify(t));
  else await SecureStore.deleteItemAsync(KEY);
  emit();
}

export function getTokens() {
  return current;
}

async function doRefresh(): Promise<Tokens | null> {
  if (!current?.refreshToken) {
    await saveTokens(null);
    return null;
  }
  try {
    const res = await refreshAsync(
      { clientId: SB_CLIENT_ID, refreshToken: current.refreshToken },
      SB_DISCOVERY,
    );
    const next: Tokens = {
      accessToken: res.accessToken,
      refreshToken: res.refreshToken ?? current.refreshToken,
      expiresAt: Date.now() + (res.expiresIn ?? 3600) * 1000,
    };
    await saveTokens(next);
    return next;
  } catch {
    await saveTokens(null);
    return null;
  }
}

/** Rafraîchit le token (un seul refresh à la fois). */
export function refreshTokens() {
  if (!refreshing) {
    refreshing = doRefresh().finally(() => {
      refreshing = null;
    });
  }
  return refreshing;
}

/** Renvoie un access token valide, en le rafraîchissant s'il expire dans moins d'une minute. */
export async function getValidAccessToken(): Promise<string | null> {
  if (!current) return null;
  if (current.expiresAt - Date.now() < 60_000) {
    const t = await refreshTokens();
    return t?.accessToken ?? null;
  }
  return current.accessToken;
}
