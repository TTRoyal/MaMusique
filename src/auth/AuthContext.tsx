import React, { createContext, useCallback, useContext, useEffect, useState } from 'react';
import * as WebBrowser from 'expo-web-browser';
import { exchangeCodeAsync, makeRedirectUri, useAuthRequest } from 'expo-auth-session';
import { SB_CLIENT_ID, SB_DISCOVERY, SB_SCOPES } from '../config';
import { Tokens, loadTokens, saveTokens, subscribe } from './tokenStore';

WebBrowser.maybeCompleteAuthSession();

type AuthState = {
  ready: boolean;
  tokens: Tokens | null;
  redirectUri: string;
  loggingIn: boolean;
  error: string | null;
  login: () => Promise<void>;
  logout: () => Promise<void>;
};

const AuthContext = createContext<AuthState | null>(null);

export function AuthProvider({ children }: { children: React.ReactNode }) {
  const [ready, setReady] = useState(false);
  const [tokens, setTokens] = useState<Tokens | null>(null);
  const [loggingIn, setLoggingIn] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // En build de dev : mamusique://callback. Dans Expo Go : exp://<ip>:8081/--/callback.
  const redirectUri = makeRedirectUri({ scheme: 'mamusique', path: 'callback' });

  const [request, , promptAsync] = useAuthRequest(
    {
      clientId: SB_CLIENT_ID,
      scopes: SB_SCOPES,
      redirectUri,
      usePKCE: true,
    },
    SB_DISCOVERY,
  );

  useEffect(() => {
    const unsub = subscribe(setTokens);
    loadTokens().finally(() => setReady(true));
    return unsub;
  }, []);

  const login = useCallback(async () => {
    if (!SB_CLIENT_ID) {
      setError("EXPO_PUBLIC_SB_CLIENT_ID n'est pas défini (voir .env.example).");
      return;
    }
    if (!request) return;
    setError(null);
    setLoggingIn(true);
    try {
      const result = await promptAsync();
      if (result.type !== 'success') {
        if (result.type === 'error') setError(result.error?.message ?? 'Connexion refusée');
        return;
      }
      const res = await exchangeCodeAsync(
        {
          clientId: SB_CLIENT_ID,
          code: result.params.code,
          redirectUri,
          extraParams: { code_verifier: request.codeVerifier ?? '' },
        },
        SB_DISCOVERY,
      );
      await saveTokens({
        accessToken: res.accessToken,
        refreshToken: res.refreshToken,
        expiresAt: Date.now() + (res.expiresIn ?? 3600) * 1000,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoggingIn(false);
    }
  }, [request, promptAsync, redirectUri]);

  const logout = useCallback(() => saveTokens(null), []);

  return (
    <AuthContext.Provider value={{ ready, tokens, redirectUri, loggingIn, error, login, logout }}>
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth doit être utilisé dans <AuthProvider>');
  return ctx;
}
