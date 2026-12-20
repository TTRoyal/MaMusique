import { StyleSheet, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';
import { colors } from '../theme';
import { MiniPlayer } from './MiniPlayer';

/** Conteneur des écrans hors onglets : affiche le mini-lecteur en bas. */
export function Screen({ children }: { children: React.ReactNode }) {
  return (
    <SafeAreaView edges={['bottom']} style={styles.container}>
      <View style={{ flex: 1 }}>{children}</View>
      <MiniPlayer />
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({ container: { flex: 1, backgroundColor: colors.bg } });
