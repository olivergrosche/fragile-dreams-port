package io.super7.fragiledreams;

import android.content.Intent;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import org.libsdl.app.SDLActivity;

/** Fragile Dreams. Spieldaten: Android/data/io.super7.fragiledreams/files/game (sys, files, tmd.bin), Spielcode: files/code im privaten Speicher. Beides macht SetupActivity. */
public class GameActivity extends SDLActivity {
    private boolean ready;

    @Override
    protected void onCreate(Bundle state) {
        ready = new File(getExternalFilesDir(null), "game/sys/main.dol").canRead() && SetupActivity.hasCode(this);
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().getAttributes().layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        if (!ready) {
            startActivity(new android.content.Intent(this, SetupActivity.class));
            finish();
        }
    }

    private static final int TRANSLATION = 0x8001, PICK = 71;

    /** Das gewählte Archiv einer Übersetzung (mods.rs); das Spielmenü sagt, was daraus wurde. */
    private static native void translation(String path);

    /** Das Spielmenü fragt nach einer Übersetzung. */
    @Override
    protected boolean onUnhandledMessage(int command, Object value) {
        if (command != TRANSLATION) return super.onUnhandledMessage(command, value);
        try {
            startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .putExtra(DocumentsContract.EXTRA_INITIAL_URI, DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:Download")), PICK);
        } catch (android.content.ActivityNotFoundException e) {
            android.util.Log.w("FragileDreams", "Dateiauswahl", e);
        }
        return true;
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (request != PICK) {
            super.onActivityResult(request, result, data);
            return;
        }
        if (result != RESULT_OK || data == null || data.getData() == null) return;
        android.net.Uri from = data.getData();
        File copy = new File(getCacheDir(), "translation");
        new Thread(() -> {
            try (java.io.InputStream in = getContentResolver().openInputStream(from); java.io.FileOutputStream out = new java.io.FileOutputStream(copy)) {
                // (Ein ganzes Abbild ist keine Übersetzung.)
                byte[] part = new byte[1 << 16];
                long all = 0;
                for (int n; (n = in.read(part)) > 0 && all < 1L << 30; all += n) out.write(part, 0, n);
            } catch (java.io.IOException | RuntimeException e) {
                android.util.Log.w("FragileDreams", "Übersetzung", e);
            }
            translation(copy.getAbsolutePath());
        }).start();
    }

    static boolean german() {
        return java.util.Locale.getDefault().getLanguage().equals("de");
    }

    @Override
    protected String[] getLibraries() {
        return ready ? new String[] {"SDL3", "main"} : new String[] {"SDL3"};
    }

    @Override
    protected String[] getArguments() {
        File home = getExternalFilesDir(null);
        String libs = getApplicationInfo().nativeLibraryDir;
        List<String> args = new ArrayList<>(Arrays.asList(
            "--android-home", home.getAbsolutePath(),
            "--android-env", "FD_CODE_FOLDER=" + new File(getFilesDir(), "code"),
            "--android-env", "FD_LANG=" + java.util.Locale.getDefault().getLanguage(),
            "--data", home.getAbsolutePath(),
            "--disc", new File(home, "game").getAbsolutePath()));
        args.addAll(driver(home, libs));
        // Nur für Tests: am start ... --es args "--seconds 30 --mute"
        String extra = getIntent() == null ? null : getIntent().getStringExtra("args");
        if (extra != null && !extra.trim().isEmpty()) {
            args.addAll(Arrays.asList(extra.trim().split("\\s+")));
        }
        return args.toArray(new String[0]);
    }

    /**
     * Der Vulkan-Treiber: ein eigener aus files/driver (meta.json und Bibliothek), sonst der beigelegte Turnip, der des
     * Tablets nur mit files/driver/system. Eine Bibliothek lädt Android nur aus dem privaten Ordner der App.
     */
    private List<String> driver(File home, String libs) {
        File own = new File(home, "driver"), copy = new File(getFilesDir(), "driver"), tmp = new File(getCacheDir(), "driver");
        List<String> none = new ArrayList<>();
        // Turnip kennt nur Adreno-Chips.
        if (new File(own, "system").exists() || !new File("/dev/kgsl-3d0").exists()) return none;
        try {
            boolean given = new File(own, "meta.json").isFile();
            String name = new org.json.JSONObject(new String(read(given ? new java.io.FileInputStream(new File(own, "meta.json"))
                : getAssets().open("driver/meta.json")), "UTF-8")).getString("libraryName");
            if (!name.equals(new File(name).getName())) return none;
            copy.mkdirs();
            tmp.mkdirs();
            byte[] library = read(given ? new java.io.FileInputStream(new File(own, name)) : getAssets().open("driver/" + name));
            try (java.io.FileOutputStream out = new java.io.FileOutputStream(new File(copy, name))) {
                out.write(library);
            }
            List<String> env = new ArrayList<>();
            for (String pair : new String[] {"WII_ADRENOTOOLS_DRIVER=" + copy + "/", "WII_ADRENOTOOLS_NAME=" + name,
                "WII_ADRENOTOOLS_TMP=" + tmp + "/", "WII_NATIVE_LIB_DIR=" + libs + "/"}) {
                env.add("--android-env");
                env.add(pair);
            }
            return env;
        } catch (Exception e) {
            android.util.Log.w("FragileDreams", "Treiber nicht verwendet", e);
            return none;
        }
    }

    private static byte[] read(java.io.InputStream from) throws java.io.IOException {
        try (java.io.InputStream in = from) {
            return in.readAllBytes();
        }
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
