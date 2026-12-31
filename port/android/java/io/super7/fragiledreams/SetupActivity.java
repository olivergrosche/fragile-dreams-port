package io.super7.fragiledreams;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.StatFs;
import android.provider.DocumentsContract;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;

/**
 * Der erste Start: Der Spieler wählt sein Abbild, dann holt das Programm die Dateien daraus und baut den Spielcode auf dem Gerät
 * (setup.rs). Danach, und bei jedem weiteren Start sofort, geht es ins Spiel. Läuft in einem eigenen Prozess, der dann endet.
 */
public class SetupActivity extends Activity {
    private static final int PICK = 1;
    private static final long GB = 1L << 30;
    // Was dieses Spiel ausmacht.
    private static final String TITLE = "Fragile\nDreams";
    private static final int ACCENT = 0xffb04a68, SHADE = 0x101628, NEEDED = 7;
    private static final String DISC_DE = "deiner eigenen Disc (Europa, R2GP99)", DISC_EN = "of your own disc (Europe, R2GP99)";

    private final Handler clock = new Handler(Looper.getMainLooper());
    private TextView text;
    private Button button;
    private ProgressBar bar;
    private int missing;
    private boolean working;

    /** 0 nichts, 1 nur der Spielcode, 2 auch die Dateien des Spiels. */
    private static native int prepare(String home, String code, String support, String loader, String language);

    /** Mit dem geöffneten Abbild, oder -1 mit dem Spiel, das schon da ist. */
    private static native void begin(int image);

    /** Tausendstel und was geschieht, "!" und ein Fehler, oder "=" für fertig. */
    private static native String progress();

    static boolean hasCode(Activity a) {
        String[] files = new File(a.getFilesDir(), "code").list((folder, name) -> name.endsWith(".code"));
        return files != null && files.length > 0;
    }

    private static String t(String german, String english) {
        return GameActivity.german() ? german : english;
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            System.loadLibrary("SDL3");
            System.loadLibrary("main");
            File support = new File(getFilesDir(), "support");
            unpack(support);
            missing = prepare(getExternalFilesDir(null).getAbsolutePath(), new File(getFilesDir(), "code").getAbsolutePath(), support.getAbsolutePath(),
                getApplicationInfo().nativeLibraryDir + "/libmusl.so", GameActivity.german() ? "de" : "en");
        } catch (IOException | UnsatisfiedLinkError e) {
            show();
            say(t("Dieses Gerät kann das Programm nicht starten.\n", "This device cannot start the program.\n") + e);
            button.setVisibility(View.GONE);
            return;
        }
        if (missing == 0) {
            play();
            return;
        }
        show();
        ask();
    }

    /** Was der Compiler auf dem Gerät braucht, einmal je Fassung der App. */
    private void unpack(File to) throws IOException {
        File done = new File(to, "version");
        String version = String.valueOf(new File(getPackageCodePath()).lastModified());
        if (done.isFile() && version.equals(new String(read(new java.io.FileInputStream(done)), StandardCharsets.UTF_8))) return;
        for (String name : new String(read(getAssets().open("support.txt")), StandardCharsets.UTF_8).trim().split("\\s+")) {
            write(new File(to, name), read(getAssets().open("support/" + name)));
        }
        write(done, version.getBytes(StandardCharsets.UTF_8));
    }

    private static byte[] read(InputStream from) throws IOException {
        try (InputStream in = from) {
            return in.readAllBytes();
        }
    }

    private static void write(File to, byte[] what) throws IOException {
        to.getParentFile().mkdirs();
        try (FileOutputStream out = new FileOutputStream(to)) {
            out.write(what);
        }
    }

    private int dp(float v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private void show() {
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().getAttributes().layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        FrameLayout all = new FrameLayout(this);
        all.setBackgroundColor(0xff000000 | SHADE);
        ImageView picture = new ImageView(this);
        picture.setScaleType(ImageView.ScaleType.CENTER_CROP);
        TextView title = new TextView(this);
        title.setText(TITLE);
        title.setTextColor(Color.WHITE);
        title.setTextSize(54);
        title.setLineSpacing(0, 0.85f);
        try {
            picture.setImageBitmap(BitmapFactory.decodeStream(getAssets().open("start/hintergrund.jpg")));
            title.setTypeface(Typeface.createFromAsset(getAssets(), "start/titel.ttf"));
        } catch (IOException | RuntimeException e) {
            android.util.Log.w("FragileDreams", "Startbild", e);
        }
        all.addView(picture, new FrameLayout.LayoutParams(-1, -1));
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setGravity(Gravity.CENTER_VERTICAL);
        column.setPadding(dp(48), dp(20), dp(28), dp(20));
        column.setBackground(new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, new int[] {0xe6000000 | SHADE, 0xd8000000 | SHADE, 0xb0000000 | SHADE, SHADE}));
        column.addView(title);
        text = new TextView(this);
        text.setTextColor(Color.rgb(232, 236, 244));
        text.setTextSize(16);
        text.setPadding(0, dp(12), dp(80), dp(14));
        column.addView(text);
        bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        bar.setMax(1000);
        bar.setProgressTintList(android.content.res.ColorStateList.valueOf(ACCENT));
        bar.setVisibility(View.GONE);
        LinearLayout.LayoutParams wide = new LinearLayout.LayoutParams(dp(380), dp(16));
        wide.bottomMargin = dp(12);
        column.addView(bar, wide);
        button = new Button(this);
        button.setAllCaps(false);
        button.setTextSize(18);
        button.setTextColor(Color.WHITE);
        GradientDrawable round = new GradientDrawable();
        round.setColor(ACCENT);
        round.setCornerRadius(dp(10));
        button.setBackground(round);
        button.setPadding(dp(26), dp(10), dp(26), dp(10));
        column.addView(button, new LinearLayout.LayoutParams(-2, -2));
        all.addView(column, new FrameLayout.LayoutParams(dp(560), -1));
        setContentView(all);
        button.requestFocus();
    }

    private void say(String what) {
        text.setText(what);
    }

    private void ask() {
        working = false;
        bar.setVisibility(View.GONE);
        button.setVisibility(View.VISIBLE);
        long free = Math.min(new StatFs(getExternalFilesDir(null).getPath()).getAvailableBytes(), new StatFs(getFilesDir().getPath()).getAvailableBytes());
        long needed = missing == 2 ? NEEDED : 3;
        String room = free < needed * GB ? t("\n\nZu wenig Platz: Frei sind " + free / GB + " GB, gebraucht werden etwa " + needed + " GB.", "\n\nNot enough space: " + free / GB + " GB free, about " + needed + " GB needed.") : "";
        if (missing == 2) {
            say(t("Wähle das Abbild " + DISC_DE + " als .rvz oder .wia. Die Datei muss auf diesem Gerät liegen.\n\nDie App richtet das Spiel dann einmalig ein. Das dauert einige Minuten, braucht etwa " + NEEDED + " GB Platz und lädt 150 MB aus dem Internet (den Rust-Compiler).",
                "Choose the image " + DISC_EN + " as .rvz or .wia. The file has to be on this device.\n\nThe app then sets up the game once. This takes a few minutes, needs about " + NEEDED + " GB of space and downloads 150 MB (the Rust compiler).") + room);
            button.setText(t("Abbild wählen", "Choose the image"));
            button.setOnClickListener(v -> startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .putExtra(DocumentsContract.EXTRA_INITIAL_URI, DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:Download")), PICK));
        } else {
            say(t("Die Spieldateien sind schon da. Die App muss das Spiel nur noch einrichten. Das dauert einige Minuten und lädt 150 MB aus dem Internet (den Rust-Compiler).",
                "The game files are already here. The app only has to set up the game. This takes a few minutes and downloads 150 MB (the Rust compiler).") + room);
            button.setText(t("Einrichten", "Set up"));
            button.setOnClickListener(v -> work(-1));
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (request != PICK || result != RESULT_OK || data == null || data.getData() == null) return;
        Uri image = data.getData();
        try (ParcelFileDescriptor file = getContentResolver().openFileDescriptor(image, "r")) {
            work(file.detachFd());
        } catch (IOException | RuntimeException e) {
            failed(t("Die Datei lässt sich nicht öffnen.\n", "The file cannot be opened.\n") + e.getMessage());
        }
    }

    private void work(int image) {
        working = true;
        button.setVisibility(View.GONE);
        bar.setVisibility(View.VISIBLE);
        begin(image);
        clock.post(this::look);
    }

    private void look() {
        String now = progress();
        if (now.equals("=")) {
            play();
        } else if (now.startsWith("!")) {
            failed(now.substring(1));
        } else {
            int at = now.indexOf(' ');
            bar.setProgress(Integer.parseInt(now.substring(0, at)));
            say(now.substring(at + 1) + " …\n\n" + t("Bitte lass die App so lange geöffnet. Wird die Einrichtung unterbrochen, starte die App einfach neu.",
                "Please keep the app open until this is done. If the setup is interrupted, just start the app again."));
            clock.postDelayed(this::look, 200);
        }
    }

    private void failed(String why) {
        new AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert).setMessage(why).setPositiveButton("OK", null).show();
        if (!new File(getExternalFilesDir(null), "game/sys/main.dol").canRead()) missing = 2;
        else missing = 1;
        ask();
    }

    private void play() {
        startActivity(new Intent(this, GameActivity.class));
        finish();
        // Gibt den Speicher der Einrichtung frei, sobald das Spiel vorn ist.
        clock.postDelayed(() -> android.os.Process.killProcess(android.os.Process.myPid()), 1500);
    }

    @Override
    public void onBackPressed() {
        if (!working) super.onBackPressed();
    }

    @Override
    public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        WindowInsetsController bars = getWindow().getInsetsController();
        if (focus && bars != null) {
            bars.hide(WindowInsets.Type.systemBars());
            bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        }
    }
}
