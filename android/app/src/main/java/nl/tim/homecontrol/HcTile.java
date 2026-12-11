package nl.tim.homecontrol;

import android.app.PendingIntent;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

/** Quick Settings-tegel: één entiteit aan/uit zetten (lamp, airco, scène, ...). */
public abstract class HcTile extends TileService {
    abstract int index();

    private String entity() {
        return Native.tileEntity(Bridge.dir(this), index());
    }

    @Override
    public void onStartListening() {
        refresh();
    }

    @Override
    public void onTileAdded() {
        refresh();
    }

    private void refresh() {
        Bridge.BG.execute(() -> {
            String id = entity();
            if (id == null || id.isEmpty()) {
                post(null);
                return;
            }
            post(Native.entity(Bridge.dir(this), id));
        });
    }

    private void post(String[] r) {
        Tile t = getQsTile();
        if (t == null) return;
        if (r == null || r.length < 7) {
            t.setLabel("Home Control " + (index() + 1));
            if (Build.VERSION.SDK_INT >= 29) t.setSubtitle("Kies in de app");
            t.setState(Tile.STATE_INACTIVE);
            t.setIcon(Icon.createWithResource(this, R.drawable.ic_tile));
        } else {
            boolean on = "1".equals(r[3]);
            boolean avail = "1".equals(r[4]);
            String domain = r[0].contains(".") ? r[0].substring(0, r[0].indexOf('.')) : "";
            boolean run = domain.equals("scene") || domain.equals("script") || domain.equals("button");
            t.setLabel(r[1]);
            if (Build.VERSION.SDK_INT >= 29) t.setSubtitle(r[2]);
            t.setState(!avail ? Tile.STATE_UNAVAILABLE : (on && !run) ? Tile.STATE_ACTIVE : Tile.STATE_INACTIVE);
            t.setIcon(Icon.createWithBitmap(Bridge.bitmap(r[5], 96, 0xFFFFFFFF)));
            t.setContentDescription(r[1] + ", " + r[2]);
        }
        t.updateTile();
    }

    @Override
    public void onClick() {
        String id;
        try { id = entity(); } catch (Throwable e) { id = ""; }
        if (id == null || id.isEmpty()) {
            openApp(null);
            return;
        }
        Tile t = getQsTile();
        if (t != null && t.getState() != Tile.STATE_UNAVAILABLE) {
            // meteen omklappen voor een vlot gevoel; daarna de echte toestand
            t.setState(t.getState() == Tile.STATE_ACTIVE ? Tile.STATE_INACTIVE : Tile.STATE_ACTIVE);
            t.updateTile();
        }
        final String target = id;
        Bridge.BG.execute(() -> {
            Native.tap(Bridge.dir(this), target);
            try { Thread.sleep(700); } catch (InterruptedException ignored) { }
            post(Native.entity(Bridge.dir(this), target));
            Bridge.refreshWidgets(this);
        });
    }

    private void openApp(String entity) {
        PendingIntent pi = Bridge.openApp(this, entity, 40 + index());
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(pi);
        } else {
            try { pi.send(); } catch (Exception ignored) { }
        }
    }
}
