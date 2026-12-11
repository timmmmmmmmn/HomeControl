package nl.tim.homecontrol;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.IBinder;
import org.json.JSONArray;
import org.json.JSONObject;

/** Houdt een websocket naar HA open en toont meldingen van notify.mobile_app_*. */
public class PushService extends Service {
    static final String CH_SERVICE = "verbinding";
    static final String CH_DEFAULT = "meldingen";
    private Thread worker;
    private Notification.Builder status;

    @Override
    public IBinder onBind(Intent i) { return null; }

    @Override
    public void onCreate() {
        super.onCreate();
        NotificationManager nm = getSystemService(NotificationManager.class);
        if (nm.getNotificationChannel(CH_SERVICE) == null) {
            NotificationChannel s = new NotificationChannel(CH_SERVICE, "Verbinding met Home Assistant", NotificationManager.IMPORTANCE_MIN);
            s.setDescription("Nodig om meldingen te ontvangen; mag je verbergen");
            s.setShowBadge(false);
            nm.createNotificationChannel(s);
        }
        if (nm.getNotificationChannel(CH_DEFAULT) == null) {
            nm.createNotificationChannel(new NotificationChannel(CH_DEFAULT, "Meldingen", NotificationManager.IMPORTANCE_HIGH));
        }
        status = new Notification.Builder(this, CH_SERVICE)
                .setSmallIcon(R.drawable.ic_tile)
                .setContentTitle("Home Control")
                .setContentText("Verbinden…")
                .setOngoing(true)
                .setContentIntent(Bridge.openApp(this, null, 90));
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(1, status.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else {
            startForeground(1, status.build());
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (worker == null || !worker.isAlive()) {
            worker = new Thread(() -> {
                Native.push(Bridge.dir(this), this);
                stopSelf();
            }, "hc-push");
            worker.start();
        }
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        Native.pushStop();
        super.onDestroy();
    }

    /** Vanuit Rust: verbindingsstatus in de vaste melding. */
    public void status(String s) {
        status.setContentText(s);
        getSystemService(NotificationManager.class).notify(1, status.build());
    }

    /** Vanuit Rust: een melding van HA tonen (zelfde opties als de officiële app, voor zover zinnig). */
    public void show(String title, String message, String json) {
        NotificationManager nm = getSystemService(NotificationManager.class);
        JSONObject d;
        try { d = new JSONObject(json == null || json.equals("null") ? "{}" : json); } catch (Exception e) { d = new JSONObject(); }
        String tag = d.optString("tag", "");
        int id = tag.isEmpty() ? (int) (System.currentTimeMillis() & 0x7fffffff) : tag.hashCode();
        if ("clear_notification".equals(message)) {
            nm.cancel(tag, id);
            return;
        }
        if (message != null && message.startsWith("command_")) return;
        String channel = d.optString("channel", CH_DEFAULT);
        if (nm.getNotificationChannel(channel) == null) {
            int imp = NotificationManager.IMPORTANCE_DEFAULT;
            switch (d.optString("importance", "")) {
                case "high": case "max": imp = NotificationManager.IMPORTANCE_HIGH; break;
                case "low": imp = NotificationManager.IMPORTANCE_LOW; break;
                case "min": imp = NotificationManager.IMPORTANCE_MIN; break;
            }
            nm.createNotificationChannel(new NotificationChannel(channel, channel, imp));
        }
        String url = d.optString("clickAction", d.optString("url", ""));
        PendingIntent open = url.isEmpty() || url.startsWith("/") ? Bridge.openApp(this, null, 91)
                : PendingIntent.getActivity(this, id, new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification.Builder b = new Notification.Builder(this, channel)
                .setSmallIcon(R.drawable.ic_tile)
                .setContentTitle(title)
                .setContentText(message)
                .setStyle(new Notification.BigTextStyle().bigText(message))
                .setContentIntent(open)
                .setAutoCancel(!d.optBoolean("sticky", false))
                .setOngoing(d.optBoolean("persistent", false));
        String color = d.optString("color", "");
        try { b.setColor(color.isEmpty() ? 0xFF04B6FF : Color.parseColor(color)); } catch (Exception ignored) { b.setColor(0xFF04B6FF); }
        if (!d.optString("subject", "").isEmpty()) b.setSubText(d.optString("subject"));
        JSONArray actions = d.optJSONArray("actions");
        for (int i = 0; actions != null && i < Math.min(3, actions.length()); i++) {
            JSONObject a = actions.optJSONObject(i);
            if (a == null) continue;
            String act = a.optString("action", "");
            String uri = a.optString("uri", "");
            PendingIntent pi;
            if ("URI".equals(act) && !uri.isEmpty()) {
                pi = PendingIntent.getActivity(this, id * 10 + i, new Intent(Intent.ACTION_VIEW, Uri.parse(uri)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
            } else {
                Intent ai = new Intent(this, NotifyAction.class).putExtra("action", act).putExtra("tag", tag).putExtra("id", id);
                pi = PendingIntent.getBroadcast(this, id * 10 + i, ai, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
            }
            b.addAction(new Notification.Action.Builder(null, a.optString("title", act), pi).build());
        }
        nm.notify(tag, id, b.build());
    }

    static void startIfWanted(Context c) {
        if (c.getSharedPreferences("hc", 0).getBoolean("push", false)) {
            try { c.startForegroundService(new Intent(c, PushService.class)); } catch (Exception ignored) { }
        }
    }
}
