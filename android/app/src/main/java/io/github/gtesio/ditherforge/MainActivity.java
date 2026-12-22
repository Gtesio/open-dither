package io.github.gtesio.ditherforge;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.media.MediaScannerConnection;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Process;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.util.Log;
import android.view.WindowInsets;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;

/**
 * Hosts the Rust UI (libdither_forge.so, see crates/dither-android) and gives it what
 * NativeActivity lacks: the system file picker and the shared folders. Rust calls
 * these methods over JNI from its own thread (crates/dither-app/src/android.rs).
 */
public class MainActivity extends NativeActivity {
    private static final String TAG = "DitherForge";
    private static final int REQ_PICK = 1;
    private static final long KEEP_PICKED_MS = 3L * 24 * 3600 * 1000;

    private long pendingKey;
    private boolean pendingFolder;
    /** "key\npath\npath…" once the picker has answered; read by pollPicked. */
    private String answer;
    /** System bars, cutout and keyboard, in pixels: "left,top,right,bottom". */
    private volatile String insets = "0,0,0,0";

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.Q
                && checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE)
                        != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {Manifest.permission.WRITE_EXTERNAL_STORAGE}, 2);
        }
        new Thread(this::cleanPicked).start();
        // The native surface spans the whole window, under the status and navigation
        // bars: tell Rust how much to keep clear.
        getWindow().getDecorView().setOnApplyWindowInsetsListener((v, in) -> {
            int l, t, r, b;
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets i = in.getInsets(
                        WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                l = i.left; t = i.top; r = i.right;
                b = Math.max(i.bottom, in.getInsets(WindowInsets.Type.ime()).bottom);
            } else {
                l = in.getSystemWindowInsetLeft(); t = in.getSystemWindowInsetTop();
                r = in.getSystemWindowInsetRight(); b = in.getSystemWindowInsetBottom();
            }
            insets = l + "," + t + "," + r + "," + b;
            return v.onApplyWindowInsets(in);
        });
    }

    /**
     * The Rust event loop never returns and cannot start twice in a process, while
     * NativeActivity.onDestroy waits for it: the app would hang. End the process, and
     * start again if Android only wanted to recreate the activity. That happens for the
     * changes a manifest cannot declare, such as new system colours from the wallpaper.
     */
    @Override
    protected void onDestroy() {
        if (isChangingConfigurations()) {
            Log.i(TAG, "recreated: restarting");
            startActivity(new Intent(this, RestartActivity.class));
        }
        Process.killProcess(Process.myPid());
        super.onDestroy();
    }

    /** Nothing here closes the app: when it happens, the log must say who asked. */
    @Override
    public void finish() {
        Log.w(TAG, "finish", new Throwable());
        super.finish();
    }

    // --- Called from Rust ------------------------------------------------------------

    /** Opens the system picker; mimes is a comma-separated list such as "image/*,video/*". */
    public void pickFiles(long key, String mimes, boolean many, boolean folder) {
        runOnUiThread(() -> {
            synchronized (this) {
                pendingKey = key;
                pendingFolder = folder;
                answer = null;
            }
            Intent i;
            if (folder) {
                i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            } else {
                i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                String[] list = mimes.split(",");
                i.setType(list.length == 1 ? list[0] : "*/*");
                if (list.length > 1) {
                    i.putExtra(Intent.EXTRA_MIME_TYPES, list);
                }
                i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many);
            }
            try {
                startActivityForResult(i, REQ_PICK);
            } catch (Exception e) {
                Log.e(TAG, "picker", e);
                finish(key, new ArrayList<>());
            }
        });
    }

    /** The picker's answer, once: "key\npath…" (no paths if cancelled), else null. */
    public synchronized String pollPicked() {
        String a = answer;
        answer = null;
        return a;
    }

    /** Absolute path of a shared folder: "Pictures", "Movies" or "Documents". */
    public String sharedDir(String kind) {
        return Environment.getExternalStoragePublicDirectory(kind).getAbsolutePath();
    }

    /** System bars, cutout and keyboard in pixels: "left,top,right,bottom". */
    public String insets() {
        return insets;
    }

    /** Back with nothing left to close: keep the app, and the work in it, alive. */
    public void toBackground() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    /** Adds an exported file to the gallery and opens the share sheet for it. */
    public void shareFile(String path) {
        MediaScannerConnection.scanFile(this, new String[] {path}, null, (p, uri) -> {
            if (uri == null) {
                Log.w(TAG, "share: not indexed: " + p);
                return;
            }
            String type = getContentResolver().getType(uri);
            Intent send = new Intent(Intent.ACTION_SEND)
                    .setType(type != null ? type : "*/*")
                    .putExtra(Intent.EXTRA_STREAM, uri)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            send.setClipData(ClipData.newRawUri(null, uri));
            runOnUiThread(() -> startActivity(Intent.createChooser(send, null)));
        });
    }

    /** The app's cache folder, used as TMPDIR. */
    public String cacheDir() {
        return getCacheDir().getAbsolutePath();
    }

    /** Where the APK's native libraries (and the bundled ffmpeg) are unpacked. */
    public String nativeLibDir() {
        return getApplicationInfo().nativeLibraryDir;
    }

    // --- Picker results ----------------------------------------------------------------

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQ_PICK) {
            return;
        }
        final long key;
        final boolean folder;
        synchronized (this) {
            key = pendingKey;
            folder = pendingFolder;
        }
        List<Uri> uris = new ArrayList<>();
        if (resultCode == RESULT_OK && data != null) {
            if (data.getClipData() != null) {
                for (int n = 0; n < data.getClipData().getItemCount(); n++) {
                    uris.add(data.getClipData().getItemAt(n).getUri());
                }
            } else if (data.getData() != null) {
                uris.add(data.getData());
            }
        }
        // Copy off the UI thread: videos can be large.
        new Thread(() -> {
            List<String> paths = new ArrayList<>();
            File dir = new File(pickedDir(), Long.toString(System.currentTimeMillis()));
            try {
                if (folder && !uris.isEmpty()) {
                    paths.add(copyTree(uris.get(0), dir).getAbsolutePath());
                } else {
                    for (Uri u : uris) {
                        paths.add(copy(u, dir, displayName(u, "file")).getAbsolutePath());
                    }
                }
            } catch (Exception e) {
                Log.e(TAG, "copy", e);
            }
            finish(key, paths);
        }).start();
    }

    private synchronized void finish(long key, List<String> paths) {
        StringBuilder b = new StringBuilder(Long.toString(key));
        for (String p : paths) {
            b.append('\n').append(p);
        }
        answer = b.toString();
    }

    private File copy(Uri uri, File dir, String name) throws Exception {
        dir.mkdirs();
        File out = new File(dir, name.replace('/', '_'));
        ContentResolver cr = getContentResolver();
        try (InputStream in = cr.openInputStream(uri);
                OutputStream o = new FileOutputStream(out)) {
            byte[] buf = new byte[1 << 16];
            int n;
            while ((n = in.read(buf)) > 0) {
                o.write(buf, 0, n);
            }
        }
        return out;
    }

    /** Copies the files directly inside a picked folder (for batch processing). */
    private File copyTree(Uri tree, File dir) throws Exception {
        dir.mkdirs();
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(
                tree, DocumentsContract.getTreeDocumentId(tree));
        String[] cols = {
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        };
        try (Cursor c = getContentResolver().query(children, cols, null, null, null)) {
            while (c != null && c.moveToNext()) {
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(c.getString(2))) {
                    continue;
                }
                Uri doc = DocumentsContract.buildDocumentUriUsingTree(tree, c.getString(0));
                copy(doc, dir, c.getString(1));
            }
        }
        return dir;
    }

    private String displayName(Uri uri, String fallback) {
        try (Cursor c = getContentResolver().query(
                uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) {
                return c.getString(0);
            }
        } catch (Exception e) {
            Log.w(TAG, "name", e);
        }
        return fallback;
    }

    /** Copies of picked files. Not in the cache, which Android may empty at any time. */
    private File pickedDir() {
        return new File(getNoBackupFilesDir(), "picked");
    }

    /** The autosaved work (autosave.rs), which names the file it is about. */
    private String session() {
        try {
            return new String(Files.readAllBytes(
                    new File(getFilesDir(), "data/session.json").toPath()), StandardCharsets.UTF_8);
        } catch (Exception e) {
            return "";
        }
    }

    /** Drops picked copies older than a few days, except the one in use. */
    private void cleanPicked() {
        File[] old = pickedDir().listFiles();
        if (old == null) {
            return;
        }
        long now = System.currentTimeMillis();
        String session = session();
        for (File f : old) {
            if (now - f.lastModified() > KEEP_PICKED_MS
                    && !session.contains("/picked/" + f.getName() + "/")) {
                delete(f);
            }
        }
    }

    private static void delete(File f) {
        File[] kids = f.listFiles();
        if (kids != null) {
            for (File k : kids) {
                delete(k);
            }
        }
        f.delete();
    }
}
