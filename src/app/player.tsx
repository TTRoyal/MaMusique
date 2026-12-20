import { useEffect, useState } from 'react';
import { LayoutChangeEvent, Pressable, StyleSheet, Text, View, useWindowDimensions } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';
import { router } from 'expo-router';
import { useAudioPlayerStatus } from 'expo-audio';
import { areLiked, likeTracks } from '../api/sb';
import { Artwork } from '../components/Artwork';
import { usePlayer } from '../player/PlayerContext';
import { colors, formatDuration } from '../theme';

export default function PlayerScreen() {
  const { current, player, toggle, next, previous, seek, error, queue, index } = usePlayer();
  const status = useAudioPlayerStatus(player);
  const { width } = useWindowDimensions();
  const [barWidth, setBarWidth] = useState(1);
  const [liked, setLiked] = useState<boolean | null>(null);

  useEffect(() => {
    setLiked(null);
    if (!current) return;
    areLiked([current.id])
      .then(([v]) => setLiked(v))
      .catch(() => setLiked(null));
  }, [current]);

  if (!current) {
    return (
      <SafeAreaView style={styles.container}>
        <Text style={styles.sub}>Rien en lecture.</Text>
      </SafeAreaView>
    );
  }

  const duration = status.duration || current.duration || 0;
  const progress = duration > 0 ? status.currentTime / duration : 0;

  const onToggleLike = async () => {
    if (liked == null) return;
    const nextVal = !liked;
    setLiked(nextVal);
    try {
      await likeTracks([current.id], nextVal);
    } catch {
      setLiked(!nextVal);
    }
  };

  return (
    <SafeAreaView style={styles.container}>
      <Pressable onPress={() => router.back()} hitSlop={16} style={styles.close}>
        <Text style={styles.closeText}>⌄</Text>
      </Pressable>

      <View style={styles.art}>
        <Artwork uri={current.thumbnail} size={Math.min(width - 48, 360)} />
      </View>

      <View style={styles.meta}>
        <View style={{ flex: 1 }}>
          <Text style={styles.title} numberOfLines={1}>
            {current.title}
          </Text>
          <Pressable onPress={() => current.artistId && router.push(`/artist/${current.artistId}`)}>
            <Text style={styles.sub} numberOfLines={1}>
              {current.artist}
            </Text>
          </Pressable>
        </View>
        {liked != null && (
          <Pressable onPress={onToggleLike} hitSlop={12}>
            <Text style={[styles.like, liked && { color: colors.accent }]}>{liked ? '♥' : '♡'}</Text>
          </Pressable>
        )}
      </View>

      <Pressable
        onLayout={(e: LayoutChangeEvent) => setBarWidth(e.nativeEvent.layout.width)}
        onPress={(e) => duration > 0 && seek((e.nativeEvent.locationX / barWidth) * duration)}
        style={styles.barHit}
      >
        <View style={styles.bar}>
          <View style={[styles.barFill, { width: `${progress * 100}%` }]} />
        </View>
      </Pressable>
      <View style={styles.times}>
        <Text style={styles.time}>{formatDuration(status.currentTime)}</Text>
        <Text style={styles.time}>{formatDuration(duration)}</Text>
      </View>

      <View style={styles.controls}>
        <Pressable onPress={previous} hitSlop={12}>
          <Text style={styles.ctrl}>⏮</Text>
        </Pressable>
        <Pressable onPress={toggle} style={styles.playBtn}>
          <Text style={styles.playText}>{status.playing ? '❚❚' : '▶'}</Text>
        </Pressable>
        <Pressable onPress={next} hitSlop={12} disabled={index + 1 >= queue.length}>
          <Text style={[styles.ctrl, index + 1 >= queue.length && { opacity: 0.3 }]}>⏭</Text>
        </Pressable>
      </View>

      {status.isBuffering && <Text style={styles.info}>Chargement…</Text>}
      {!!error && <Text style={styles.error}>{error}</Text>}
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: colors.bg, paddingHorizontal: 24 },
  close: { alignSelf: 'flex-start', paddingVertical: 8 },
  closeText: { color: colors.text, fontSize: 28 },
  art: { alignItems: 'center', marginTop: 16 },
  meta: { flexDirection: 'row', alignItems: 'center', marginTop: 32, gap: 12 },
  title: { color: colors.text, fontSize: 22, fontWeight: '700' },
  sub: { color: colors.textMuted, fontSize: 16, marginTop: 4 },
  like: { color: colors.text, fontSize: 28 },
  barHit: { paddingVertical: 12, marginTop: 20 },
  bar: { height: 4, borderRadius: 2, backgroundColor: '#444' },
  barFill: { height: 4, borderRadius: 2, backgroundColor: colors.text },
  times: { flexDirection: 'row', justifyContent: 'space-between' },
  time: { color: colors.textMuted, fontSize: 12 },
  controls: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-evenly', marginTop: 24 },
  ctrl: { color: colors.text, fontSize: 32 },
  playBtn: { width: 72, height: 72, borderRadius: 36, backgroundColor: colors.text, alignItems: 'center', justifyContent: 'center' },
  playText: { color: '#000', fontSize: 26 },
  info: { color: colors.textMuted, textAlign: 'center', marginTop: 16 },
  error: { color: colors.danger, textAlign: 'center', marginTop: 16 },
});
