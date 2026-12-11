package nl.tim.homecontrol;

import android.app.NativeActivity;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.window.OnBackInvokedDispatcher;

/** NativeActivity met levenscyclus naar Rust, en verzoeken van widgets/meldingen om iets te openen. */
public class MainActivity extends NativeActivity {
    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Bridge.remember(getIntent());
        // Android 13+: terug komt niet meer als toets binnen; Rust beslist (blad dicht, tabblad terug, of app naar achtergrond)
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, Native::back);
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        Native.back();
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
