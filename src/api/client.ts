import { SB_API_BASE } from '../config';
import { getValidAccessToken, refreshTokens } from '../auth/tokenStore';

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
    public body?: unknown,
  ) {
    super(message);
  }
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * Appelle l'API SB'Music v1 avec le token OAuth.
 * - 401 : rafraîchit le token puis réessaie une fois.
 * - 429 : attend `Retry-After` (max 30 s) puis réessaie une fois.
 */
export async function sbFetch<T>(path: string, init: RequestInit = {}, retry = true): Promise<T> {
  const token = await getValidAccessToken();
  if (!token) throw new ApiError(401, 'Non connecté');

  const res = await fetch(`${SB_API_BASE}${path}`, {
    ...init,
    headers: {
      Accept: 'application/json',
      ...(init.body ? { 'Content-Type': 'application/json' } : {}),
      ...init.headers,
      Authorization: `Bearer ${token}`,
    },
  });

  if (res.status === 401 && retry) {
    const t = await refreshTokens();
    if (t) return sbFetch<T>(path, init, false);
  }
  if (res.status === 429 && retry) {
    const after = Number(res.headers.get('Retry-After') ?? '5');
    await sleep(Math.min(after, 30) * 1000);
    return sbFetch<T>(path, init, false);
  }

  const text = await res.text();
  const body = text ? safeJson(text) : null;
  if (!res.ok) {
    const msg =
      (body && typeof body === 'object' && 'error' in body && String((body as any).error)) ||
      `Erreur ${res.status}`;
    throw new ApiError(res.status, msg, body);
  }
  return body as T;
}

function safeJson(text: string) {
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}
