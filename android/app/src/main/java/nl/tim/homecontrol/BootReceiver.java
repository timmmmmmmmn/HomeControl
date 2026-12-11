package nl.tim.homecontrol;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Na herstart of update: meldingendienst weer aan en widgets verversen. */
public class BootReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        PushService.startIfWanted(c);
        HomeWidget.updateAll(c.getApplicationContext());
    }
}
