package id.tinydroid.suite;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.os.Process;
import android.util.Log;

/**
 * Starts itself again in the ways that apps have found for it, and says whether it is in a new process then:
 * am start -n id.tinydroid.suite/.Ulang --es cara sendiri|feniks|antar, as tests/ulang.sh does.
 */
public class Ulang extends Activity {
    private static int seen;
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        String how = getIntent().getStringExtra("cara");
        Log.i("Ulang", (how == null ? "kembali" : how) + " " + seen++ + (b == null ? "" : " dengan keadaan"));
        if (how == null) return;
        Intent again = new Intent(this, Ulang.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        if (how.equals("sendiri")) { startActivity(again); System.exit(0); }
        startActivity(new Intent(this, Feniks.class).putExtra("cara", how).putExtra("pid", Process.myPid()).putExtra("lagi", again));
    }

    /** Lives in another process, from where it starts the app again. */
    public static class Feniks extends Activity {
        @Override protected void onCreate(Bundle b) {
            super.onCreate(b);
            boolean kill = getIntent().getStringExtra("cara").equals("feniks");
            if (kill) Process.killProcess(getIntent().getIntExtra("pid", -1));
            startActivity(getIntent().<Intent>getParcelableExtra("lagi"));
            finish();
            if (kill) Runtime.getRuntime().exit(0);
        }
        @Override protected void onDestroy() { super.onDestroy(); Process.killProcess(Process.myPid()); }
    }

    /** Keeps something that cannot be read again, beside other things: tests/pergi.sh. */
    public static class Sisa extends Activity {
        static class Rusak implements android.os.Parcelable {
            @Override public int describeContents() { return 0; }
            @Override public void writeToParcel(android.os.Parcel p, int f) { p.writeInt(7); }
        }
        @Override protected void onCreate(Bundle b) {
            super.onCreate(b);
            if (b == null) { Log.i("Ulang", "sisa: new"); return; }
            Bundle in = b.getBundle("in");
            java.util.Map<?, ?> m = (java.util.Map<?, ?>) in.getSerializable("map");
            Log.i("Ulang", "sisa: " + b.getInt("n") + " " + b.containsKey("bad") + " " + in.getString("s") + " " + m.get("list") + " " + m.containsKey("bad") + " " + in.containsKey("row") + " " + ends(this));
        }
        @Override protected void onSaveInstanceState(Bundle b) {
            super.onSaveInstanceState(b);
            java.util.HashMap<String, Object> m = new java.util.HashMap<>();
            m.put("list", new java.util.ArrayList<>(java.util.Arrays.asList(1, "two"))); m.put("bad", new java.util.ArrayList<>(java.util.Arrays.asList(1, new Rusak())));
            Bundle in = new Bundle();
            in.putString("s", "text"); in.putSerializable("map", m); in.putParcelableArray("row", new android.os.Parcelable[] { new Rusak() });
            b.putInt("n", 5); b.putParcelable("bad", new Rusak()); b.putBundle("in", in);
        }
    }

    /** One can see through the page above this one: both come back. */
    public static class Bawah extends Activity {
        @Override protected void onCreate(Bundle b) { super.onCreate(b); Log.i("Ulang", "below: " + (b == null ? "new" : "again")); if (b == null) startActivity(new Intent(this, Atas.class)); }
        @Override protected void onStop() { super.onStop(); Log.i("Ulang", "below: stopped"); }
    }
    public static class Atas extends Activity {
        @Override protected void onCreate(Bundle b) { super.onCreate(b); Log.i("Ulang", "above: " + (b == null ? "new" : "again")); }
    }

    /** Opens a page in the browser of the computer, or is where that page sends us back to: tests/tautan.sh. */
    public static class Jawab extends Activity {
        @Override protected void onCreate(Bundle b) {
            super.onCreate(b);
            String u = getIntent().getDataString();
            Log.i("Suite", (b == null ? "answer " : "still there ") + u);
            if (u == null && b == null) startActivity(new Intent(Intent.ACTION_VIEW, android.net.Uri.parse("https://contoh.test/masuk?redirect_uri=id.tinydroid.suite:/kembali")));
        }
    }

    /** Has nothing to do here, says so, and goes */
    public static class Pamit extends Activity {
        @Override protected void onCreate(Bundle b) { super.onCreate(b); android.widget.Toast.makeText(this, "There is nothing to do here", android.widget.Toast.LENGTH_LONG).show(); finish(); }
    }
    /** Cannot live with what it has kept */
    public static class Gagal extends Activity {
        @Override protected void onCreate(Bundle b) { super.onCreate(b); Log.i("Ulang", "falls: " + (b == null ? "new" : "again") + " " + ends(this)); if (b != null) throw new IllegalStateException("nobody has set this"); }
    }

    /** Why the app ended the last times, the last one first: 13 the system ended it, 4 it fell */
    static String ends(Activity a) {
        StringBuilder s = new StringBuilder("ends");
        for (android.app.ApplicationExitInfo x : a.getSystemService(android.app.ActivityManager.class).getHistoricalProcessExitReasons(null, 0, 0)) s.append(' ').append(x.getReason()).append(Math.abs(System.currentTimeMillis() - x.getTimestamp()) < 60_000 ? "" : "?");
        return s.toString();
    }
}
