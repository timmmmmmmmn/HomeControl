package nl.tim.homecontrol;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.view.View;
import android.widget.RemoteViews;

/** Startschermwidget met tot zes apparaten. Tik op het rondje = aan/uit, op de tekst = app openen. */
public class HomeWidget extends AppWidgetProvider {
    static final String TAP = "nl.tim.homecontrol.WIDGET_TAP";
    static final int[] CELLS = {R.id.c0, R.id.c1, R.id.c2, R.id.c3, R.id.c4, R.id.c5};
    static final int[] ICONS = {R.id.i0, R.id.i1, R.id.i2, R.id.i3, R.id.i4, R.id.i5};
    static final int[] NAMES = {R.id.n0, R.id.n1, R.id.n2, R.id.n3, R.id.n4, R.id.n5};
    static final int[] STATES = {R.id.s0, R.id.s1, R.id.s2, R.id.s3, R.id.s4, R.id.s5};

    @Override
    public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        PendingResult pr = goAsync();
        Bridge.BG.execute(() -> {
            try {
                for (int id : ids) render(c, m, id);
            } finally {
                pr.finish();
            }
        });
    }

    @Override
    public void onDeleted(Context c, int[] ids) {
        Bridge.BG.execute(() -> {
            for (int id : ids) Native.widgetSet(Bridge.dir(c), id, new String[0]);
        });
    }

    @Override
    public void onReceive(Context c, Intent i) {
        if (TAP.equals(i.getAction())) {
            String entity = i.getStringExtra("entity");
            PendingResult pr = goAsync();
            Bridge.BG.execute(() -> {
                try {
                    if (entity != null) Native.tap(Bridge.dir(c), entity);
                    try { Thread.sleep(700); } catch (InterruptedException ignored) { }
                    updateAllSync(c);
                    Bridge.refreshTiles(c);
                } finally {
                    pr.finish();
                }
            });
            return;
        }
        super.onReceive(c, i);
    }

    static void updateAll(Context c) {
        Bridge.BG.execute(() -> updateAllSync(c));
    }

    static void updateAllSync(Context c) {
        AppWidgetManager m = AppWidgetManager.getInstance(c);
        for (int id : m.getAppWidgetIds(new ComponentName(c, HomeWidget.class))) render(c, m, id);
    }

    static void render(Context c, AppWidgetManager m, int wid) {
        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget);
        String[] ids = Native.widgetGet(Bridge.dir(c), wid);
        if (ids == null || ids.length == 0) {
            v.setViewVisibility(R.id.empty, View.VISIBLE);
            v.setViewVisibility(R.id.row0, View.GONE);
            v.setViewVisibility(R.id.row1, View.GONE);
            Intent cfg = new Intent(c, WidgetConfig.class)
                    .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, wid)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            v.setOnClickPendingIntent(R.id.root, PendingIntent.getActivity(c, 1000 + wid, cfg,
                    PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
            m.updateAppWidget(wid, v);
            return;
        }
        v.setViewVisibility(R.id.empty, View.GONE);
        v.setViewVisibility(R.id.row0, View.VISIBLE);
        v.setViewVisibility(R.id.row1, ids.length > 3 ? View.VISIBLE : View.GONE);
        String[] rows = Native.entities(Bridge.dir(c), ids);
        for (int i = 0; i < CELLS.length; i++) {
            if (i >= ids.length || rows == null || rows.length < (i + 1) * 7) {
                v.setViewVisibility(CELLS[i], i < 3 && ids.length > 3 || i >= 3 && i < ids.length ? View.INVISIBLE : View.GONE);
                continue;
            }
            int o = i * 7;
            boolean on = "1".equals(rows[o + 3]);
            int color = 0xFF000000 | (int) Long.parseLong(rows[o + 6]);
            v.setViewVisibility(CELLS[i], View.VISIBLE);
            v.setTextViewText(NAMES[i], rows[o + 1]);
            v.setTextViewText(STATES[i], rows[o + 2]);
            v.setImageViewBitmap(ICONS[i], Bridge.bitmap(rows[o + 5], 72, on ? color : 0xFF8E8E93));
            Intent tap = new Intent(c, HomeWidget.class).setAction(TAP).putExtra("entity", ids[i]);
            v.setOnClickPendingIntent(ICONS[i], PendingIntent.getBroadcast(c, wid * 10 + i, tap,
                    PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
            v.setOnClickPendingIntent(CELLS[i], Bridge.openApp(c, "entity:" + ids[i], 2000 + wid * 10 + i));
        }
        m.updateAppWidget(wid, v);
    }
}
