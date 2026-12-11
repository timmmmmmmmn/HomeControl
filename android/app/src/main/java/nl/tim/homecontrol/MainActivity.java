package nl.tim.homecontrol;

import android.app.NativeActivity;
import android.content.Intent;
import android.os.Bundle;

/** NativeActivity met levenscyclus naar Rust, en verzoeken van widgets/meldingen om iets te openen.
 *  Terug regelt Slint zelf (OnBackInvokedCallback → Key.Back → App.back). */
public class MainActivity extends NativeActivity {
    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Bridge.remember(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        Bridge.remember(intent);
    }

    @Override
    protected void onResume() {
        super.onResume();
        try { Native.lifecycle(true); } catch (Throwable ignored) { }
    }

    @Override
    protected void onPause() {
        super.onPause();
        try { Native.lifecycle(false); } catch (Throwable ignored) { }
        Bridge.refreshTiles(this);
        Bridge.refreshWidgets(this);
    }
}
