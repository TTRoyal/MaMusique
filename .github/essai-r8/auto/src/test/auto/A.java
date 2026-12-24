package test.auto;
import android.app.Activity; import android.content.ComponentName; import android.media.browse.MediaBrowser;
import android.media.session.*; import android.media.MediaMetadata; import android.os.*; import android.util.Log; import java.util.*;
/** Se comporte comme Android Auto : ouvre la bibliothèque de MaMusique et la commande. */
public class A extends Activity {
  MediaBrowser b; MediaController c; Handler h = new Handler(Looper.getMainLooper()); int wait = 0;
  void log(String s) { Log.i("AUTOTEST", s); }
  void at(int ms, Runnable r) { h.postDelayed(r, ms); }
  void state(String k) {
    MediaMetadata m = c.getMetadata(); PlaybackState s = c.getPlaybackState();
    log(k + " title=" + (m == null ? null : m.getString(MediaMetadata.METADATA_KEY_TITLE)) + " state=" + (s == null ? -1 : s.getState())
      + " queue=" + (c.getQueue() == null ? 0 : c.getQueue().size()) + " actions=" + (s == null ? 0 : s.getCustomActions().size())
      + " art=" + (m != null && (m.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART) != null || m.getBitmap(MediaMetadata.METADATA_KEY_ART) != null || m.getBitmap(MediaMetadata.METADATA_KEY_DISPLAY_ICON) != null)));
  }
  void open(String id) {
    b.subscribe(id, new MediaBrowser.SubscriptionCallback() {
      public void onChildrenLoaded(String p, List<MediaBrowser.MediaItem> l) {
        StringBuilder t = new StringBuilder(); for (MediaBrowser.MediaItem i : l) t.append(i.getMediaId()).append(';');
        log("children " + p + " n=" + l.size() + " " + t);
        if (p.equals("root")) for (MediaBrowser.MediaItem i : l) open(i.getMediaId());
        for (MediaBrowser.MediaItem i : l) if (i.getMediaId().equals("playlist/p1")) open("playlist/p1");
        b.unsubscribe(p);
      }
      public void onError(String p) { log("error " + p); }
    });
  }
  protected void onCreate(Bundle x) {
    super.onCreate(x);
    b = new MediaBrowser(this, new ComponentName("com.ttroyal.mamusique", "com.ttroyal.mamusique.player.PlaybackService"), new MediaBrowser.ConnectionCallback() {
      public void onConnectionFailed() { log("connection failed"); }
      public void onConnected() {
        log("connected root=" + b.getRoot()); c = new MediaController(A.this, b.getSessionToken()); open("root");
        at(9000, () -> c.getTransportControls().playFromMediaId("play|tab/liked|t2", null));
        at(16000, () -> { state("play"); for (PlaybackState.CustomAction a : c.getPlaybackState().getCustomActions()) { log("custom " + a.getAction()); }
          for (PlaybackState.CustomAction a : c.getPlaybackState().getCustomActions()) if (a.getAction().toLowerCase().contains("like")) c.getTransportControls().sendCustomAction(a, null); });
        at(18000, () -> c.getTransportControls().seekTo(38000));
        at(50000, () -> state("transition"));
        at(51000, () -> c.getTransportControls().skipToNext());
        at(56000, () -> state("next"));
        at(57000, () -> c.getTransportControls().playFromSearch("essai", null));
        at(65000, () -> { state("search"); c.getTransportControls().pause(); });
        at(67000, () -> { state("pause"); log("done"); b.disconnect(); finish(); });
      }
    }, null);
    b.connect();
  }
}
