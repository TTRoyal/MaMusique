export const colors = {
  bg: '#121212',
  surface: '#1E1E1E',
  surfaceAlt: '#2A2A2A',
  text: '#FFFFFF',
  textMuted: '#A7A7A7',
  accent: '#7C5CFF',
  danger: '#FF5A5F',
};

export function formatDuration(s?: number) {
  if (s == null || !Number.isFinite(s)) return '';
  const m = Math.floor(s / 60);
  const sec = Math.floor(s % 60);
  return `${m}:${sec.toString().padStart(2, '0')}`;
}
