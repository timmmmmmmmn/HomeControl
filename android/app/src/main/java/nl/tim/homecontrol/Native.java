package nl.tim.homecontrol;

/** Rust-functies (libhomecontrol.so). Alles met netwerk: niet op de hoofddraad aanroepen. */
public final class Native {
    static {
        System.loadLibrary("c++_shared");
        System.loadLibrary("homecontrol");
    }
    private Native() {}

    /** Entiteit die op Quick Settings-tegel `index` (0..4) staat, of "". */
    public static native String tileEntity(String dir, int index);
    /** [id, naam, toestand, aan(1/0), beschikbaar(1/0), icoonpad, kleur] */
    public static native String[] entity(String dir, String id);
    /** Zelfde, voor meerdere entiteiten achter elkaar (7 velden per stuk). */
    public static native String[] entities(String dir, String[] ids);
    /** Aan/uit of uitvoeren. Leeg = gelukt, anders de foutmelding. */
    public static native String tap(String dir, String id);
    public static native String adjust(String dir, String id, int delta);
    /** MDI-pad als ARGB-pixels. */
    public static native int[] icon(String path, int size, int argb);
    /** [id, naam, soort]* voor de kiezer. */
    public static native String[] pickList(String dir);
    public static native String[] widgetGet(String dir, int widgetId);
    public static native void widgetSet(String dir, int widgetId, String[] ids);
    public static native void lifecycle(boolean resumed);
    public static native void back();
    /** Blokkeert: houdt het meldingenkanaal open. */
    public static native void push(String dir, PushService svc);
    public static native void pushStop();
    public static native String fireAction(String dir, String action);
}
