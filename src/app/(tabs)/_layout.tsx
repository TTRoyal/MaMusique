import { ColorValue, Text, View } from 'react-native';
import { BottomTabBar, Tabs } from 'expo-router/tabs';
import { MiniPlayer } from '../../components/MiniPlayer';
import { colors } from '../../theme';

const icon = (glyph: string) =>
  function TabIcon({ color }: { color: ColorValue }) {
    return <Text style={{ color, fontSize: 18 }}>{glyph}</Text>;
  };

export default function TabsLayout() {
  return (
    <View style={{ flex: 1, backgroundColor: colors.bg }}>
      <Tabs
        screenOptions={{
          headerStyle: { backgroundColor: colors.bg },
          headerTintColor: colors.text,
          tabBarStyle: { backgroundColor: colors.bg, borderTopColor: colors.surface },
          tabBarActiveTintColor: colors.text,
          tabBarInactiveTintColor: colors.textMuted,
        }}
        tabBar={(props) => (
          <View>
            <MiniPlayer />
            <BottomTabBar {...props} />
          </View>
        )}
      >
        <Tabs.Screen name="index" options={{ title: 'Accueil', tabBarIcon: icon('⌂') }} />
        <Tabs.Screen name="search" options={{ title: 'Recherche', tabBarIcon: icon('⌕') }} />
        <Tabs.Screen name="library" options={{ title: 'Bibliothèque', tabBarIcon: icon('♫') }} />
      </Tabs>
    </View>
  );
}
