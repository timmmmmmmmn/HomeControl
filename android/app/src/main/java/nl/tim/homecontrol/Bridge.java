package nl.tim.homecontrol;

import android.Manifest;
import android.app.Activity;
import android.app.PendingIntent;
import android.app.StatusBarManager;
import android.appwidget.AppWidgetManager;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.graphics.drawable.Icon;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Build;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.Settings;
import android.service.quicksettings.TileService;
import android.view.View;
import android.view.WindowInsetsController;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONObject;

/** Dunne Android-brug voor Rust. Alle logica zit in Rust. */
public final class Bridge {
    private Bridge() {}

    static final ExecutorService BG = Executors.newCachedThreadPool();
    private static volatile String openRequest = "";

    static String dir(Context c) {
        return c.getFilesDir().getAbsolutePath();
    }

    static void remember(Intent i) {
        if (i == null) return;
        String e = i.getStringExtra("open");
        if (e != null) openRequest = e;
    }

    public static String takeOpen(Context c) {
        String r = openRequest;
        openRequest = "";
        return r;
    }

    public static void openUrl(Activity a, String url) {
        a.runOnUiThread(() -> {
            try {
                a.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (Exception ignored) { }
        });
    }

    public static void toBackground(Activity a) {
        a.runOnUiThread(() -> a.moveTaskToBack(true));
    }

    public static void copy(Activity a, String text) {
        a.runOnUiThread(() -> {
            ClipboardManager cm = a.getSystemService(ClipboardManager.class);
            cm.setPrimaryClip(ClipData.newPlainText("Home Control", text));
        });
    }

    public static void haptic(Activity a, int kind) {
        Vibrator v = a.getSystemService(Vibrator.class);
        if (v == null || !v.hasVibrator()) return;
        int effect = kind == 1 ? VibrationEffect.EFFECT_HEAVY_CLICK : kind == 3 ? VibrationEffect.EFFECT_DOUBLE_CLICK : VibrationEffect.EFFECT_TICK;
        if (kind == 2) effect = VibrationEffect.EFFECT_CLICK;
        try { v.vibrate(VibrationEffect.createPredefined(effect)); } catch (Exception ignored) { }
    }

    public static void requestNotifications(Activity a) {
        if (Build.VERSION.SDK_INT >= 33
                && a.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            a.runOnUiThread(() -> a.requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 7));
        }
    }

    public static void setDark(Activity a, boolean dark) {
        a.runOnUiThread(() -> {
            if (Build.VERSION.SDK_INT >= 30) {
                WindowInsetsController c = a.getWindow().getInsetsController();
                if (c == null) return;
                int bits = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                c.setSystemBarsAppearance(dark ? 0 : bits, bits);
            } else {
                View d = a.getWindow().getDecorView();
                int f = d.getSystemUiVisibility();
                d.setSystemUiVisibility(dark ? f & ~View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR : f | View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR);
            }
        });
    }

    public static void refreshTiles(Context c) {
        Class<?>[] tiles = {Tile1.class, Tile2.class, Tile3.class, Tile4.class, Tile5.class};
        for (Class<?> t : tiles) {
            try { TileService.requestListeningState(c, new ComponentName(c, t)); } catch (Exception ignored) { }
        }
    }

    public static void refreshWidgets(Context c) {
        HomeWidget.updateAll(c.getApplicationContext());
    }

    public static void addTile(Activity a, int index) {
        Class<?>[] tiles = {Tile1.class, Tile2.class, Tile3.class, Tile4.class, Tile5.class};
        if (index < 0 || index >= tiles.length) return;
        if (Build.VERSION.SDK_INT < 33) {
            a.runOnUiThread(() -> android.widget.Toast.makeText(a, "Veeg het snelmenu omlaag, tik op het potlood en sleep \"Home Control " + (index + 1) + "\" erin.", android.widget.Toast.LENGTH_LONG).show());
            return;
        }
        a.runOnUiThread(() -> {
            StatusBarManager sb = a.getSystemService(StatusBarManager.class);
            String[] names = {"Home Control 1", "Home Control 2", "Home Control 3", "Home Control 4", "Home Control 5"};
            sb.requestAddTileService(new ComponentName(a, tiles[index]), names[index],
                    Icon.createWithResource(a, R.drawable.ic_tile), a.getMainExecutor(), r -> refreshTiles(a));
        });
    }

    public static void pinWidget(Activity a) {
        AppWidgetManager m = a.getSystemService(AppWidgetManager.class);
        if (m != null && m.isRequestPinAppWidgetSupported()) {
            m.requestPinAppWidget(new ComponentName(a, HomeWidget.class), null, null);
        }
    }

    public static void setPush(Activity a, boolean on) {
        Context c = a.getApplicationContext();
        Intent i = new Intent(c, PushService.class);
        if (on) {
            try { c.startForegroundService(i); } catch (Exception e) { android.util.Log.w("homecontrol", "push", e); }
        } else {
            BG.execute(Native::pushStop);
            c.stopService(i);
        }
        c.getSharedPreferences("hc", 0).edit().putBoolean("push", on).apply();
    }

    public static long versionCode(Context c) {
        try {
            return c.getPackageManager().getPackageInfo(c.getPackageName(), 0).getLongVersionCode();
        } catch (Exception e) {
            return 0;
        }
    }

    /** Telefoongegevens voor de Mobile App-integratie (JSON). */
    public static String deviceInfo(Context c) {
        JSONObject o = new JSONObject();
        try {
            String name = Settings.Global.getString(c.getContentResolver(), "device_name");
            if (name == null || name.isEmpty()) name = Build.MODEL;
            o.put("device_name", name);
            o.put("manufacturer", Build.MANUFACTURER);
            o.put("model", Build.MODEL);
            o.put("os_version", Build.VERSION.RELEASE);
            o.put("app_version", "1.0." + versionCode(c));
            Intent b = c.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
            if (b != null) {
                int level = b.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
                int scale = b.getIntExtra(BatteryManager.EXTRA_SCALE, 100);
                o.put("battery_level", Math.round(level * 100f / Math.max(1, scale)));
                int st = b.getIntExtra(BatteryManager.EXTRA_STATUS, -1);
                o.put("battery_state", st == BatteryManager.BATTERY_STATUS_CHARGING ? "Laadt op"
                        : st == BatteryManager.BATTERY_STATUS_FULL ? "Vol"
                        : st == BatteryManager.BATTERY_STATUS_DISCHARGING ? "Ontlaadt" : "Laadt niet");
                int plug = b.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0);
                o.put("is_charging", plug != 0);
                o.put("charger_type", plug == BatteryManager.BATTERY_PLUGGED_AC ? "Stopcontact"
                        : plug == BatteryManager.BATTERY_PLUGGED_USB ? "USB"
                        : plug == BatteryManager.BATTERY_PLUGGED_WIRELESS ? "Draadloos" : "Geen");
                o.put("battery_temperature", b.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0) / 10.0);
            }
        } catch (Exception ignored) { }
        return o.toString();
    }

    /** Installeert een gedownloade APK via PackageInstaller (zelfde sleutel vereist). */
    public static void installApk(Activity a, String path) {
        if (!a.getPackageManager().canRequestPackageInstalls()) {
            a.runOnUiThread(() -> {
                try {
                    a.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:" + a.getPackageName())));
                } catch (Exception ignored) { }
            });
            return;
        }
        try {
            PackageInstaller pi = a.getPackageManager().getPackageInstaller();
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            int id = pi.createSession(params);
            PackageInstaller.Session s = pi.openSession(id);
            File f = new File(path);
            try (InputStream in = new FileInputStream(f); OutputStream out = s.openWrite("homecontrol.apk", 0, f.length())) {
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
                s.fsync(out);
            }
            int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            PendingIntent sender = PendingIntent.getBroadcast(a, 3, new Intent(a, InstallReceiver.class), flags);
            s.commit(sender.getIntentSender());
            s.close();
        } catch (Exception e) {
            android.util.Log.w("homecontrol", "installeren mislukt", e);
        }
    }

    /** Opent de app (eventueel met een entiteit). */
    static PendingIntent openApp(Context c, String open, int req) {
        Intent i = new Intent(c, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        if (open != null) i.putExtra("open", open);
        return PendingIntent.getActivity(c, req, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    static android.graphics.Bitmap bitmap(String path, int size, int argb) {
        int[] px = Native.icon(path, size, argb);
        android.graphics.Bitmap b = android.graphics.Bitmap.createBitmap(size, size, android.graphics.Bitmap.Config.ARGB_8888);
        if (px != null && px.length == size * size) b.setPixels(px, 0, size, 0, 0, size, size);
        return b;
    }
}
