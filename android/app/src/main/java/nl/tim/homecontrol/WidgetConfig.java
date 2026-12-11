package nl.tim.homecontrol;

import android.app.Activity;
import android.appwidget.AppWidgetManager;
import android.content.Intent;
import android.os.Bundle;
import android.util.SparseBooleanArray;
import android.view.Gravity;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;
import android.widget.Toast;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Kiest welke apparaten (max. 6) op een widget komen. */
public class WidgetConfig extends Activity {
    private int wid;
    private final List<String> ids = new ArrayList<>();
    private ListView list;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        wid = getIntent().getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID);
        setResult(RESULT_CANCELED, new Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, wid));
        requestWindowFeature(android.view.Window.FEATURE_NO_TITLE);
        float dp = getResources().getDisplayMetrics().density;
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        // rand-tot-rand (Android 15+): ruimte voor status- en navigatiebalk
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            android.graphics.Insets bars = insets.getInsets(android.view.WindowInsets.Type.systemBars());
            v.setPadding((int) (16 * dp), bars.top + (int) (16 * dp), (int) (16 * dp), bars.bottom + (int) (12 * dp));
            return insets;
        });
        TextView title = new TextView(this);
        title.setText("Kies tot 6 apparaten");
        title.setTextSize(26);
        title.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        title.setPadding(0, 0, 0, (int) (12 * dp));
        root.addView(title);
        list = new ListView(this);
        list.setChoiceMode(ListView.CHOICE_MODE_MULTIPLE);
        root.addView(list, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        Button done = new Button(this);
        done.setText("Klaar");
        done.setOnClickListener(v -> save());
        root.addView(done, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));
        setContentView(root);
        TextView loading = new TextView(this);
        loading.setText("Laden…");
        loading.setGravity(Gravity.CENTER);
        list.setEmptyView(loading);
        Bridge.BG.execute(() -> {
            String[] rows = Native.pickList(Bridge.dir(this));
            String[] current = Native.widgetGet(Bridge.dir(this), wid);
            List<String> labels = new ArrayList<>();
            for (int i = 0; rows != null && i + 2 < rows.length; i += 3) {
                ids.add(rows[i]);
                labels.add(rows[i + 1] + "  ·  " + rows[i + 2]);
            }
            runOnUiThread(() -> {
                if (ids.isEmpty()) {
                    Toast.makeText(this, "Log eerst in in de app", Toast.LENGTH_LONG).show();
                    finish();
                    return;
                }
                list.setAdapter(new ArrayAdapter<>(this, android.R.layout.simple_list_item_multiple_choice, labels));
                if (current != null) {
                    List<String> cur = Arrays.asList(current);
                    for (int i = 0; i < ids.size(); i++) if (cur.contains(ids.get(i))) list.setItemChecked(i, true);
                }
            });
        });
    }

    private void save() {
        SparseBooleanArray sel = list.getCheckedItemPositions();
        List<String> chosen = new ArrayList<>();
        for (int i = 0; i < ids.size() && chosen.size() < 6; i++) if (sel.get(i)) chosen.add(ids.get(i));
        Bridge.BG.execute(() -> {
            Native.widgetSet(Bridge.dir(this), wid, chosen.toArray(new String[0]));
            HomeWidget.render(this, AppWidgetManager.getInstance(this), wid);
            runOnUiThread(() -> {
                setResult(RESULT_OK, new Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, wid));
                finish();
            });
        });
    }
}
