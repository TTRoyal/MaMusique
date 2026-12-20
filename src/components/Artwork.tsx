import { Image } from 'expo-image';
import { StyleSheet, View } from 'react-native';
import { colors } from '../theme';

export function Artwork({ uri, size = 48, round = false }: { uri?: string; size?: number; round?: boolean }) {
  const style = { width: size, height: size, borderRadius: round ? size / 2 : 6 };
  if (!uri) return <View style={[styles.placeholder, style]} />;
  return <Image source={{ uri }} style={style} contentFit="cover" transition={150} />;
}

const styles = StyleSheet.create({
  placeholder: { backgroundColor: colors.surfaceAlt },
});
