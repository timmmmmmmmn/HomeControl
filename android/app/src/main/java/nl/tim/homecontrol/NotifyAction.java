package nl.tim.homecontrol;

import android.app.NotificationManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Knop in een HA-melding: event mobile_app_notification_action naar HA. */
public class NotifyAction extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        String action = i.getStringExtra("action");
        c.getSystemService(NotificationManager.class).cancel(i.getStringExtra("tag"), i.getIntExtra("id", 0));
        if (action == null) return;
        PendingResult pr = goAsync();
        Bridge.BG.execute(() -> {
            try { Native.fireAction(Bridge.dir(c), action); } finally { pr.finish(); }
        });
    }
}
