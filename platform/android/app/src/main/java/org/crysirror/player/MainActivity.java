// SPDX-License-Identifier: MPL-2.0
// Android shell for the retained session player. Fixed sensor landscape,
// immersive edge-to-edge presentation and a full-bleed capped render surface.
// Everything engine-side (QLIE adapter, VM, resources, script processing)
// stays behind the Native C/JNI boundary: initialize/probe/start/attach/
// detach/command/destroy. The shell only owns surface lifecycle, input
// mapping, orientation policy and game-folder import.
package org.crysirror.player;
import android.app.Activity;
import android.os.*;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.util.UUID;
import java.util.concurrent.Executors;

public final class MainActivity extends Activity implements SurfaceHolder.Callback {
    private final Handler main = new Handler(Looper.getMainLooper());
    private final java.util.concurrent.ExecutorService io = Executors.newSingleThreadExecutor();
    private TextView status;
    private Spinner nls;
    /// Transparent bridge for the platform input method; the engine paints the
    /// real text field on its canvas.
    private EditText inputField;
    private boolean inputCommitted;
    private boolean inputShown;
    private int batchEditDepth;
    private String game;
    private long session;
    private SurfaceHolder activeSurface;
    private SurfaceView activeView;
    /// Buffer size currently driving the render surface, in pixels.
    private int bufferWidth, bufferHeight;
    private static final class SurfaceBinding {long session, generation;}
    private final java.util.IdentityHashMap<SurfaceHolder,SurfaceBinding> surfaces=new java.util.IdentityHashMap<>();
    private boolean resumed;
    // Process-scoped plain data and a weak owner; no Activity/View is retained.
    private static RetainedSession retainedProcessSession;
    private static java.lang.ref.WeakReference<MainActivity> sessionOwner=new java.lang.ref.WeakReference<>(null);
    private void retainSession() {
        if(session!=0 && sessionOwner.get()==this)retainedProcessSession=new RetainedSession(session,game,selectedNls,playing);
    }
    private static final class RetainedSession {
        long id; String game, nls; boolean playing;
        RetainedSession(long id,String game,String nls,boolean playing) {this.id=id;this.game=game;this.nls=nls;this.playing=playing;}
    }
    private boolean playing;
    private boolean importing;
    private Button importButton, playButton;
    private int importFiles;
    private long importBytes;
    private long down;
    private float px, py;
    private long lastBackTap;
    /// Render buffer cap on the long edge. The SurfaceView itself stays
    /// full-bleed and the compositor scales the fixed-size buffer; raise or
    /// lower this single constant to trade sharpness for GPU time.
    /// Render-surface long-edge ceiling. 0 disables the cap and renders at the
    /// view's full resolution. A capped buffer is composited at its own pixel
    /// size (setFixedSize shrinks the layer, not just the target), which either
    /// leaves the picture in a corner or needs a view scale that overflows.
    private static final int RENDER_LONG_EDGE_CAP = 0;
    private static boolean storageAccessPrompted;
    private void setStatus(String text) {
        if (status == null) return;
        status.setText(text == null ? "" : text);
        if (playing) status.setVisibility(text == null || text.isEmpty() ? View.GONE : View.VISIBLE);
    }
    private final Runnable poll = new Runnable() { public void run() {
        if (session != 0) {
            JSONObject r = command(object("op","status"));
            String phase = r.optString("phase");
            if (phase.equals("failed")) setStatus(r.optString("message"));
            else if (phase.equals("running")) setStatus("");
            else if (phase.equals("waiting_surface")) setStatus(r.optString("message","Waiting for display…"));
            else if (phase.equals("paused")) setStatus("Paused");
            else if (phase.equals("stopped")) library();
            long underrun=r.optLong("output_underrun",-1);
            if(underrun>=0 && underrun!=lastReportedUnderrun) {
                android.util.Log.i("CrySirrorPerf","output_underrun="+underrun+" (+"+(underrun-lastReportedUnderrun)+") queued="+r.optLong("output_queued",-1)+" frames="+r.optLong("frames",-1));
                lastReportedUnderrun=underrun;
            }
            syncSoftKeyboard();
        }
        main.postDelayed(this,250);
    }};
    private long lastReportedUnderrun;
    private final Runnable syncKeyboard = this::syncSoftKeyboard;
    void showSoftKeyboard() {
        if (inputField == null || !playing || !resumed) return;
        inputField.setFocusable(true);
        inputField.setFocusableInTouchMode(true);
        inputField.requestFocus();
        inputField.post(() -> {
            if (inputField == null || !playing || !resumed || !inputShown) return;
            if (!inputField.hasFocus()) inputField.requestFocus();
            android.view.inputmethod.InputMethodManager ime =
                (android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE);
            boolean shown = false;
            if (ime != null) {
                // Explicit show (flags=0): SHOW_IMPLICIT can be ignored after
                // the user dismissed the keyboard via Back or the hide button.
                shown = ime.showSoftInput(inputField, 0);
                if (!shown) {
                    ime.restartInput(inputField);
                    shown = ime.showSoftInput(inputField, 0);
                }
            }
            if (!shown && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                WindowInsetsController controller = inputField.getWindowInsetsController();
                if (controller != null) controller.show(WindowInsets.Type.ime());
            }
        });
    }
    void clearInputBuffer() {
        batchEditDepth = 0;
        if (inputField == null) return;
        inputCommitted = true;
        try {
            Editable s = inputField.getText();
            if (s != null) {
                android.view.inputmethod.BaseInputConnection.removeComposingSpans(s);
                s.clear();
            }
        } finally {
            inputCommitted = false;
        }
    }
    /// Forward any non-composing prefix from the bridge editor to the engine
    /// while leaving any active IME composing span untouched so CJK Pinyin/Kana
    /// candidate selection continues uninterrupted.
    void flushCommittedInput() {
        if (inputField == null || inputCommitted || batchEditDepth > 0) return;
        Editable s = inputField.getText();
        if (s == null || s.length() == 0) return;
        int composingStart = android.view.inputmethod.BaseInputConnection.getComposingSpanStart(s);
        int composingEnd = android.view.inputmethod.BaseInputConnection.getComposingSpanEnd(s);
        if (composingStart > composingEnd) {
            int tmp = composingStart;
            composingStart = composingEnd;
            composingEnd = tmp;
        }
        int commitEnd = (composingStart >= 0 && composingEnd > composingStart) ? composingStart : s.length();
        if (commitEnd <= 0) return;
        String text = s.subSequence(0, commitEnd).toString();
        inputCommitted = true;
        try {
            s.delete(0, commitEnd);
        } finally {
            inputCommitted = false;
        }
        if (!text.isEmpty()) command(object("op", "text", "text", text));
    }
    /// Commit any remaining text (including active composing text) before an
    /// explicit submit or canvas tap.
    void flushAllInput() {
        if (inputField == null) return;
        Editable s = inputField.getText();
        if (s == null || s.length() == 0) return;
        batchEditDepth = 0;
        android.view.inputmethod.BaseInputConnection.removeComposingSpans(s);
        flushCommittedInput();
    }
    void sendBackspace(int count) {
        if (count <= 0 || session == 0) return;
        command(object("op", "backspace", "count", count));
    }
    /// Transparent EditText bridge that preserves IME composing spans and
    /// forwards backspaces past the local composing buffer to the engine.
    private final class InputBridge extends EditText {
        InputBridge(android.content.Context context) { super(context); }
        @Override public android.view.inputmethod.InputConnection onCreateInputConnection(EditorInfo outAttrs) {
            batchEditDepth = 0;
            android.view.inputmethod.InputConnection base = super.onCreateInputConnection(outAttrs);
            if (base == null) return null;
            return new android.view.inputmethod.InputConnectionWrapper(base, true) {
                @Override public boolean beginBatchEdit() {
                    batchEditDepth++;
                    return super.beginBatchEdit();
                }
                @Override public boolean endBatchEdit() {
                    boolean result = super.endBatchEdit();
                    if (batchEditDepth > 0) batchEditDepth--;
                    if (batchEditDepth == 0) flushCommittedInput();
                    return result;
                }
                @Override public boolean commitText(CharSequence text, int newCursorPosition) {
                    boolean result = super.commitText(text, newCursorPosition);
                    if (batchEditDepth == 0) flushCommittedInput();
                    return result;
                }
                @Override public boolean finishComposingText() {
                    boolean result = super.finishComposingText();
                    if (batchEditDepth == 0) flushCommittedInput();
                    return result;
                }
                @Override public boolean deleteSurroundingText(int beforeLength, int afterLength) {
                    Editable s = getText();
                    int selStart = Math.max(0, getSelectionStart());
                    int selEnd = Math.max(0, getSelectionEnd());
                    int available = (s == null || s.length() == 0) ? 0 : Math.min(selStart, selEnd);
                    int extra = (selStart == selEnd && beforeLength > available) ? (beforeLength - available) : 0;
                    boolean result = super.deleteSurroundingText(beforeLength, afterLength);
                    if (extra > 0) sendBackspace(extra);
                    return result;
                }
                @Override public boolean deleteSurroundingTextInCodePoints(int beforeLength, int afterLength) {
                    Editable s = getText();
                    int selStart = Math.max(0, getSelectionStart());
                    int selEnd = Math.max(0, getSelectionEnd());
                    int end = Math.min(selStart, selEnd);
                    int available = (s == null || end <= 0) ? 0 : Character.codePointCount(s, 0, Math.min(end, s.length()));
                    int extra = (selStart == selEnd && beforeLength > available) ? (beforeLength - available) : 0;
                    boolean result = super.deleteSurroundingTextInCodePoints(beforeLength, afterLength);
                    if (extra > 0) sendBackspace(extra);
                    return result;
                }
                @Override public boolean sendKeyEvent(KeyEvent event) {
                    if (event != null && event.getKeyCode() == KeyEvent.KEYCODE_DEL) {
                        Editable s = getText();
                        if (s == null || s.length() == 0) {
                            if (event.getAction() == KeyEvent.ACTION_DOWN) sendBackspace(1);
                            return true;
                        }
                    }
                    return super.sendKeyEvent(event);
                }
            };
        }
        @Override public boolean onKeyDown(int keyCode, KeyEvent event) {
            if (keyCode == KeyEvent.KEYCODE_DEL) {
                Editable s = getText();
                if (s == null || s.length() == 0) {
                    sendBackspace(1);
                    return true;
                }
            }
            return super.onKeyDown(keyCode, event);
        }
        @Override public boolean onKeyUp(int keyCode, KeyEvent event) {
            if (keyCode == KeyEvent.KEYCODE_DEL) {
                Editable s = getText();
                if (s == null || s.length() == 0) return true;
            }
            return super.onKeyUp(keyCode, event);
        }
    }
    void hideSoftKeyboard() {
        if (inputField == null) return;
        android.view.inputmethod.InputMethodManager ime =
            (android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE);
        if (ime != null) ime.hideSoftInputFromWindow(inputField.getWindowToken(), 0);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            WindowInsetsController controller = inputField.getWindowInsetsController();
            if (controller != null) controller.hide(WindowInsets.Type.ime());
        }
        clearInputBuffer();
        inputField.clearFocus();
    }
    /// Raise or dismiss the soft keyboard as the engine's text field takes,
    /// re-requests (after user dismissal), or releases focus. The engine, not
    /// this shell, owns editing and painting.
    void syncSoftKeyboard() {
        if (inputField == null || session == 0 || !resumed || !hasWindowFocus()) return;
        JSONObject r = command(object("op","text_input_state"));
        boolean wanted = r.optBoolean("wanted", false) || r.optLong("wanted", 0) > 0;
        boolean focused = r.optBoolean("focused", false);
        if (focused && (wanted || !inputShown)) {
            inputShown = true;
            if (wanted) clearInputBuffer();
            showSoftKeyboard();
        } else if (!focused && inputShown) {
            inputShown = false;
            hideSoftKeyboard();
        }
    }
    static JSONObject object(Object... pairs) {
        JSONObject result = new JSONObject();
        try { for(int i=0;i<pairs.length;i+=2) result.put((String)pairs[i],pairs[i+1]); }
        catch(JSONException e) { throw new IllegalArgumentException(e); }
        return result;
    }
    static JSONObject parse(String value) {try {return new JSONObject(value);} catch(JSONException e) {return object("error",e.toString());}}
    JSONObject command(JSONObject request) {return session==0 ? new JSONObject() : parse(Native.command(session,request.toString()));}
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            WindowManager.LayoutParams attributes = getWindow().getAttributes();
            attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(attributes);
        }
        game=getPreferences(0).getString("game",null);
        requestStorageAccess();
        JSONObject init=parse(Native.initialize(getApplicationContext()));
        RetainedSession retained=(RetainedSession)getLastNonConfigurationInstance();
        if(retained==null)retained=retainedProcessSession;
        sessionOwner=new java.lang.ref.WeakReference<>(this);
        if(retained!=null && retained.playing && retained.id!=0) {
            game=retained.game;selectedNls=retained.nls;session=retained.id;showPlayer();
        } else library();
        if(init.has("error"))status.setText(init.optString("error"));main.post(poll);
    }
    /// Ask for whole-volume read access so a game can be played where it already
    /// lives. Without it Android only exposes picked folders to the SAF provider,
    /// which the native engine cannot read, and the app had to copy every game
    /// into its own storage.
    void requestStorageAccess() {
        if(storageAccessPrompted)return;
        try {
            if(android.os.Build.VERSION.SDK_INT >= 30) {
                if(!android.os.Environment.isExternalStorageManager()) {
                    storageAccessPrompted=true;
                    startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                        Uri.parse("package:"+getPackageName())));
                }
            } else if(android.os.Build.VERSION.SDK_INT >= 23) {
                if(checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE)!=android.content.pm.PackageManager.PERMISSION_GRANTED) {
                    storageAccessPrompted=true;
                    requestPermissions(new String[]{android.Manifest.permission.READ_EXTERNAL_STORAGE},2);
                }
            }
        } catch(Exception ignored) {}
    }
    boolean isAppOwnedPath(String path) {
        if(path==null)return false;
        String base=getFilesDir().getAbsolutePath();
        if(!base.endsWith(File.separator))base+=File.separator;
        return path.startsWith(base);
    }
    /// Stable per-game save directory. App-owned imports already live under a
    /// unique UUID directory; in-place folders include a path digest so two
    /// different games with the same folder name (e.g. `GameData`) never clash.
    String saveDirFor(String gamePath) {
        File dir=new File(gamePath);
        String name=dir.getName();
        if(name.isEmpty() || name.equals(".") || name.equals("..")) name="game";
        if(isAppOwnedPath(gamePath)) {
            return new File(getFilesDir(),"saves/"+name).getAbsolutePath();
        }
        String suffix;
        try {
            byte[] digest=java.security.MessageDigest.getInstance("SHA-256")
                .digest(dir.getAbsolutePath().getBytes(java.nio.charset.StandardCharsets.UTF_8));
            StringBuilder hex=new StringBuilder(12);
            for(int i=0;i<6;i++) hex.append(String.format(java.util.Locale.US,"%02x",digest[i]&0xff));
            suffix=hex.toString();
        } catch(Exception e) {
            suffix=Integer.toHexString(dir.getAbsolutePath().hashCode());
        }
        return new File(getFilesDir(),"saves/"+name+"-"+suffix).getAbsolutePath();
    }
    boolean isExternalSaveRedirectEnabled() {
        return getPreferences(0).getBoolean("external_save_redirect", false);
    }
    void setExternalSaveRedirectEnabled(boolean enabled) {
        getPreferences(0).edit().putBoolean("external_save_redirect", enabled).apply();
    }
    boolean isUnlockGalleryLogsEnabled() {
        return getPreferences(0).getBoolean("unlock_gallery_logs", false);
    }
    void setUnlockGalleryLogsEnabled(boolean enabled) {
        getPreferences(0).edit().putBoolean("unlock_gallery_logs", enabled).apply();
    }
    boolean isOverlayPcSystemDataEnabled() {
        return getPreferences(0).getBoolean("overlay_pc_system_data", false);
    }
    void setOverlayPcSystemDataEnabled(boolean enabled) {
        getPreferences(0).edit().putBoolean("overlay_pc_system_data", enabled).apply();
    }
    File findChildCaseInsensitive(File dir, String targetName) {
        File[] children = dir.listFiles();
        if (children != null) {
            for (File child : children) {
                if (child.getName().equalsIgnoreCase(targetName)) return child;
            }
        }
        return null;
    }
    boolean probeWritableDir(File dir) {
        if (!dir.isDirectory() && !dir.mkdirs()) return false;
        File probe = new File(dir, ".crysirror-write-probe-" + UUID.randomUUID());
        try (FileOutputStream out = new FileOutputStream(probe)) {
            out.write(0);
            out.flush();
            return true;
        } catch (Exception e) {
            return false;
        } finally {
            if (probe.exists()) probe.delete();
        }
    }
    /// Optional external save root `<gameRoot>/SaveData/` for in-place folders.
    /// Returns null if disabled, app-owned (SAF copy), or not writable.
    File externalSaveDirFor(String gamePath) {
        if (!isExternalSaveRedirectEnabled() || gamePath == null || isAppOwnedPath(gamePath)) {
            return null;
        }
        File gameDir = new File(gamePath);
        if (!gameDir.isDirectory()) return null;
        File existing = findChildCaseInsensitive(gameDir, "SaveData");
        File candidate = (existing != null) ? existing : new File(gameDir, "SaveData");
        if (existing != null && !existing.isDirectory()) return null;
        return probeWritableDir(candidate) ? candidate : null;
    }
    boolean existsCaseInsensitive(File target) {
        if (target.exists()) return true;
        File parent = target.getParentFile();
        if (parent == null || !parent.isDirectory()) return false;
        return findChildCaseInsensitive(parent, target.getName()) != null;
    }
    boolean copyFileAtomic(File src, File dst) {
        File parent = dst.getParentFile();
        if (parent != null && !parent.isDirectory() && !parent.mkdirs()) return false;
        File tmp = new File(parent, "." + dst.getName() + ".tmp-" + UUID.randomUUID());
        try (InputStream in = new FileInputStream(src);
             FileOutputStream out = new FileOutputStream(tmp)) {
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) != -1) out.write(buf, 0, n);
            out.getFD().sync();
            out.close();
            if (dst.exists()) return true;
            if (!tmp.renameTo(dst)) return false;
            return true;
        } catch (Exception e) {
            return false;
        } finally {
            if (tmp.exists()) tmp.delete();
        }
    }
    int migrateDirEntries(File srcDir, String relPrefix, File dstRoot, boolean skipLowerSystemData, boolean[] hadError) {
        int count = 0;
        File[] children = srcDir.listFiles();
        if (children == null) return 0;
        for (File child : children) {
            String name = child.getName();
            if (name.startsWith(".")) continue;
            if (child.isDirectory()) {
                String nextPrefix = relPrefix.isEmpty() ? name : (relPrefix + "/" + name);
                count += migrateDirEntries(child, nextPrefix, dstRoot, false, hadError);
            } else if (child.isFile()) {
                if (skipLowerSystemData && name.equals("systemdata.dat")) continue;
                String rel = relPrefix.isEmpty() ? name : (relPrefix + "/" + name);
                File target = new File(dstRoot, rel);
                if (existsCaseInsensitive(target)) continue;
                if (copyFileAtomic(child, target)) {
                    count++;
                } else {
                    hadError[0] = true;
                }
            }
        }
        return count;
    }
    /// One-time non-destructive migration of internal saves into `<gameRoot>/SaveData/`.
    /// Never overwrites existing files in `extSaveDir` and keeps internal copies as backup.
    int migrateInternalSavesOnce(String gamePath, File extSaveDir) {
        String key = "migrated_save_v1:" + gamePath;
        if (getPreferences(0).getBoolean(key, false)) return 0;
        File internalRoot = new File(saveDirFor(gamePath));
        int copied = 0;
        boolean[] hadError = new boolean[]{false};
        File[] engines = internalRoot.listFiles();
        if (engines != null) {
            for (File engDir : engines) {
                if (!engDir.isDirectory()) continue;
                File[] profiles = engDir.listFiles();
                if (profiles == null) continue;
                for (File profDir : profiles) {
                    if (!profDir.isDirectory()) continue;
                    File saveDir = new File(profDir, "save");
                    if (!saveDir.isDirectory()) continue;
                    boolean hasProperSystemData = new File(saveDir, "SystemData.dat").isFile();
                    copied += migrateDirEntries(saveDir, "", extSaveDir, hasProperSystemData, hadError);
                }
            }
        }
        if (!hadError[0]) {
            getPreferences(0).edit().putBoolean(key, true).apply();
        }
        return copied;
    }
    LinearLayout layout() {
        LinearLayout root=new LinearLayout(this);root.setOrientation(LinearLayout.VERTICAL);root.setPadding(16,16,16,16);
        setContentView(root);return root;
    }
    Button button(LinearLayout root,String title,Runnable run) {
        Button b=new Button(this);b.setText(title);b.setOnClickListener(v->run.run());root.addView(b);return b;
    }
    void library() {
        stop();playing=false;
        applySystemBars();
        LinearLayout root=layout();
        TextView title=new TextView(this);title.setText("CrySirror");title.setTextSize(30);root.addView(title);
        status=new TextView(this);status.setText("Choose a game folder to import into application storage.");root.addView(status);
        nls=new Spinner(this);root.addView(nls);
        importButton=button(root,"Import game folder…",()->startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),1));
        importButton.setEnabled(!importing);
        Switch saveRedirect=new Switch(this);
        saveRedirect.setText("Save to game SaveData/ folder");
        saveRedirect.setChecked(isExternalSaveRedirectEnabled());
        saveRedirect.setOnCheckedChangeListener((v,checked)-> {
            setExternalSaveRedirectEnabled(checked);
            setStatus(checked
                ? "External SaveData/ enabled (one-time migration on launch)"
                : "Using internal app saves");
        });
        root.addView(saveRedirect);
        Switch galleryUnlock=new Switch(this);
        galleryUnlock.setText("Unlock CG/Scene logs (in-memory only)");
        galleryUnlock.setChecked(isUnlockGalleryLogsEnabled());
        galleryUnlock.setOnCheckedChangeListener((v,checked)-> {
            setUnlockGalleryLogsEnabled(checked);
            setStatus(checked
                ? "In-memory gallery log unlock ON (saves untouched)"
                : "In-memory gallery log unlock OFF");
        });
        root.addView(galleryUnlock);
        Switch pcSystemDataOverlay=new Switch(this);
        pcSystemDataOverlay.setText("Overlay pcsavedata/SystemData.dat (in-memory only)");
        pcSystemDataOverlay.setChecked(isOverlayPcSystemDataEnabled());
        pcSystemDataOverlay.setOnCheckedChangeListener((v,checked)-> {
            setOverlayPcSystemDataEnabled(checked);
            setStatus(checked
                ? "PC SystemData overlay ON (reads pcsavedata/SystemData.dat; saves untouched)"
                : "PC SystemData overlay OFF");
        });
        root.addView(pcSystemDataOverlay);
        // Every imported folder stays playable: games live under files/games/<id>,
        // and selecting one only rebinds `game` before starting a session. The
        // previous build kept a single remembered path and silently relaunched
        // the old directory after a second import.
        java.util.List<File> games=installedGames();
        if(games.isEmpty()) {
            TextView empty=new TextView(this);empty.setText("No game imported yet.");root.addView(empty);
            playButton=null;
            return;
        }
        android.widget.ScrollView scroll=new android.widget.ScrollView(this);
        LinearLayout list=new LinearLayout(this);list.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(list);
        root.addView(scroll,new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT,0,1f));
        for(File dir:games) {
            boolean current=dir.getAbsolutePath().equals(game);
            Button entry=button(list,(current?"▶ ":"")+gameLabel(dir),()->select(dir));
            // Long-press removes an entry from the list. A copied import also
            // frees its bytes; a folder registered in place is only forgotten,
            // never deleted, because the bytes are the user's own.
            entry.setOnLongClickListener(v-> {
                String removed=dir.getAbsolutePath();
                if(isAppOwnedPath(removed)) removeImport(dir);
                else forgetPath(removed);
                android.content.SharedPreferences.Editor ed=getPreferences(0).edit().remove("label:"+removed);
                if(removed.equals(game)) {
                    game=null;
                    ed.remove("game");
                }
                ed.apply();
                library();
                return true;
            });
            if(current)playButton=entry;
        }
        if(game!=null) probe(null,game);
    }
    /// Every playable game folder: app-imported copies under files/games plus
    /// folders registered in place (no copy). Newest first.
    java.util.List<File> installedGames() {
        java.util.List<File> found=new java.util.ArrayList<>();
        File[] children=new File(getFilesDir(),"games").listFiles();
        if(children!=null) for(File child:children) if(child.isDirectory() && child.getName().matches("[0-9a-fA-F-]{36}")) found.add(child);
        for(String path:registeredPaths()) {
            File dir=new File(path);
            if(dir.isDirectory() && dir.canRead()) found.add(dir);
        }
        found.sort((a,b)->Long.compare(b.lastModified(),a.lastModified()));
        return found;
    }
    /// Folders the user added without copying, stored as absolute paths.
    java.util.List<String> registeredPaths() {
        java.util.List<String> out=new java.util.ArrayList<>();
        String stored=getPreferences(0).getString("paths","");
        if(stored==null || stored.isEmpty())return out;
        for(String line:stored.split("\n")) {
            String path=line.trim();
            if(!path.isEmpty() && !out.contains(path)) out.add(path);
        }
        return out;
    }
    void registerPath(String path) {
        if(path==null)return;
        java.util.List<String> paths=registeredPaths();
        if(paths.contains(path))return;
        paths.add(path);
        getPreferences(0).edit().putString("paths",String.join("\n",paths)).apply();
    }
    void forgetPath(String path) {
        java.util.List<String> paths=registeredPaths();
        paths.remove(path);
        getPreferences(0).edit().putString("paths",String.join("\n",paths)).apply();
    }
    /// A friendly label without touching the game bytes: the folder's own name
    /// when the import preserved one, else the detected title cached in
    /// `.crysirror-label`. Reading the directory listing stays app-scoped.
    String gameLabel(File dir) {
        File label=new File(dir,".crysirror-label");
        if(label.isFile()) {
            try(java.io.BufferedReader r=new java.io.BufferedReader(new java.io.FileReader(label))) {
                String line=r.readLine();if(line!=null && !line.trim().isEmpty())return line.trim();
            } catch(Exception ignored) {}
        }
        String cached=getPreferences(0).getString("label:"+dir.getAbsolutePath(),null);
        if(cached!=null && !cached.trim().isEmpty())return cached.trim();
        String name=dir.getName();
        return name.matches("[0-9a-fA-F-]{36}")?name.substring(0,8):name;
    }
    void select(File dir) {
        if(importing)return;
        // Switching games must tear the previous session down first: otherwise
        // surfaceChanged sees a live session and only resizes it, so the screen
        // keeps showing the game that was already running.
        if(game!=null && !game.equals(dir.getAbsolutePath())) {
            long previous=session;
            session=0;
            lastReportedUnderrun=0;
            if(previous!=0) Native.destroy(previous);
            retainedProcessSession=null;
        }
        game=dir.getAbsolutePath();
        getPreferences(0).edit().putString("game",game).apply();
        if(!isAppOwnedPath(game)) registerPath(game);
        // An empty Spinner (no probe has run yet, e.g. after deleting the
        // current game) yields null, and String.valueOf(null) is the literal
        // "null" — which the native NLS check rejects, failing the session.
        Object nlsChoice=nls.getSelectedItem();
        selectedNls=nlsChoice==null?"auto":String.valueOf(nlsChoice);
        showPlayer();
    }
    /// Detect the engine for one folder and remember its title as the list
    /// label. Entries stay clickable regardless of the probe result: a slow or
    /// failing probe must not lock the library.
    void probe(Button play,String path) {
        status.setText("Detecting engine…");
        io.execute(()-> {
            JSONObject info=parse(Native.probe(path));
            main.post(()-> {
                if(playing || isFinishing()) return;
                if(info.has("error")) {status.setText(info.optString("error"));return;}
                java.util.ArrayList<String> choices=new java.util.ArrayList<>();choices.add("auto");
                JSONArray options=info.optJSONArray("nls_options");if(options!=null) for(int i=0;i<options.length();i++) choices.add(options.optString(i));
                nls.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_spinner_dropdown_item,choices));
                String title=info.optString("title");
                status.setText(title+" · "+info.optString("engine"));
                if(play!=null)play.setEnabled(!importing);
                rememberLabel(path,title);
            });
        });
    }
    /// Cache the detected title beside the import so the list can show a real
    /// name next launch without probing every folder. Folders registered in
    /// place are only read: never write into a user's own game directory.
    void rememberLabel(String path,String title) {
        if(path==null || title==null || title.trim().isEmpty())return;
        if(!isAppOwnedPath(path)) {
            getPreferences(0).edit().putString("label:"+path,title.trim()).apply();
            return;
        }
        try(java.io.FileWriter w=new java.io.FileWriter(new File(path,".crysirror-label"))) {w.write(title.trim());} catch(Exception ignored) {}
    }
    /// The display name of the folder the user picked in the system picker,
    /// used as the label until the engine probe reports a title.
    String importedFolderName(Uri tree) {
        try {
            String id=DocumentsContract.getTreeDocumentId(tree);
            String tail=id.contains(":")?id.substring(id.lastIndexOf(':')+1):id;
            tail=tail.substring(tail.lastIndexOf('/')+1);
            return tail.isEmpty()?"":tail;
        } catch(Exception e) {return "";}
    }
    String selectedNls="auto";
    void showPlayer() {
        playing=true;
        surfaces.clear();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        applySystemBars();
        FrameLayout root=new FrameLayout(this);
        setContentView(root);
        SurfaceView view=new SurfaceView(this);
        activeView=view;
        root.addView(view,new FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT,FrameLayout.LayoutParams.MATCH_PARENT));
        activeSurface=view.getHolder();activeSurface.addCallback(this);
        status=new TextView(this);status.setText("Loading…");
        status.setTextColor(0xFFFFFFFF);status.setBackgroundColor(0x88000000);
        status.setPadding(12,8,12,8);
        FrameLayout.LayoutParams overlay=new FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.WRAP_CONTENT,FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM|Gravity.START);
        overlay.leftMargin=16;overlay.bottomMargin=16;
        root.addView(status,overlay);
        // Soft-keyboard bridge. The engine paints its own text field on the
        // canvas; Android has no native view for it, so committed characters
        // never arrived and the name prompt could not be answered. This
        // transparent one-pixel editor preserves IME composing spans and
        // forwards committed text and backspaces to the engine.
        inputField=new InputBridge(this);
        inputField.setSingleLine(true);
        inputField.setBackground(null);
        inputField.setTextColor(0x00000000);
        inputField.setTextSize(1f);
        inputField.setCursorVisible(false);
        inputField.setImeOptions(EditorInfo.IME_ACTION_DONE|EditorInfo.IME_FLAG_NO_EXTRACT_UI|EditorInfo.IME_FLAG_NO_FULLSCREEN);
        inputField.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        inputField.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
            @Override public void onTextChanged(CharSequence s,int start,int before,int count) {}
            @Override public void afterTextChanged(Editable s) {
                if(inputCommitted || batchEditDepth>0)return;
                flushCommittedInput();
            }
        });
        // The engine submits a text field on Enter, which is an InputFrame key
        // bit, not text. Flush any remaining composing text, then map Enter.
        inputField.setOnEditorActionListener((v,action,event)-> {
            if(action==EditorInfo.IME_ACTION_DONE||action==EditorInfo.IME_ACTION_GO
                || action==EditorInfo.IME_ACTION_SEND||action==EditorInfo.IME_ACTION_NEXT
                || (event!=null && event.getKeyCode()==KeyEvent.KEYCODE_ENTER)) {
                if(event!=null && event.getAction()!=KeyEvent.ACTION_DOWN) return true;
                flushAllInput();
                command(object("op","input","x",px,"y",py,"down",1L<<0));
                command(object("op","input","x",px,"y",py,"down",0));
                return true;
            }
            return false;
        });
        root.addView(inputField,new FrameLayout.LayoutParams(1,1));
        view.setOnTouchListener((v,event)-> {
            if(!playing || view.getHolder()!=activeSurface)return false;
            // Input x/y are surface pixels; the view can be larger than the
            // capped render surface, so scale by the surface frame ratio.
            android.graphics.Rect sf=view.getHolder().getSurfaceFrame();
            int vw=v.getWidth(), vh=v.getHeight();
            double sx=(sf.width()>0 && vw>0)?(double)sf.width()/vw:1.0;
            double sy=(sf.height()>0 && vh>0)?(double)sf.height()/vh:1.0;
            float nx=(float)(event.getX()*sx), ny=(float)(event.getY()*sy);
            if(!Float.isFinite(nx) || !Float.isFinite(ny))return false;
            px=nx;py=ny;
            int action=event.getActionMasked();boolean pressed=action!=MotionEvent.ACTION_UP && action!=MotionEvent.ACTION_CANCEL;
            if(action==MotionEvent.ACTION_DOWN && inputShown) flushAllInput();
            if(pressed)down|=1L<<16;else down&=~(1L<<16);
            command(object("op","input","x",px,"y",py,"down",down));
            if(action==MotionEvent.ACTION_UP && inputShown) {
                main.removeCallbacks(syncKeyboard);
                main.postDelayed(syncKeyboard, 40);
            }
            return true;
        });
    }
    /// Immersive edge-to-edge: hide system bars while a game is on screen and
    /// re-apply after dialogs or focus changes. Transient bars on swipe.
    void applySystemBars() {
        View decor=getWindow().getDecorView();
        if(Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            getWindow().setDecorFitsSystemWindows(!playing);
            WindowInsetsController controller=getWindow().getInsetsController();
            if(controller!=null) {
                if(playing) {
                    controller.hide(WindowInsets.Type.systemBars());
                    controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                } else controller.show(WindowInsets.Type.systemBars());
            }
        } else {
            int flags=View.SYSTEM_UI_FLAG_LAYOUT_STABLE|View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION|View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN;
            if(playing) flags|=View.SYSTEM_UI_FLAG_HIDE_NAVIGATION|View.SYSTEM_UI_FLAG_FULLSCREEN|View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
            decor.setSystemUiVisibility(flags);
        }
    }
    @Override public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if(hasFocus) {
            applySystemBars();
            if(playing) main.post(syncKeyboard);
        }
    }
    /// Stretch the SurfaceView when a render cap made its buffer smaller than the
    /// window. With no cap the buffer already matches the view, so no transform
    /// is applied (a stray scale would crop the picture).
    void applyBufferScale() {
        if(activeView==null) return;
        activeView.setPivotX(0f);
        activeView.setPivotY(0f);
        if(RENDER_LONG_EDGE_CAP<=0) {
            activeView.setScaleX(1f);
            activeView.setScaleY(1f);
            return;
        }
        android.graphics.Rect frame=new android.graphics.Rect();
        android.view.View decor=getWindow().getDecorView();
        decor.getWindowVisibleDisplayFrame(frame);
        int viewW=frame.width()>0?frame.width():decor.getWidth();
        int viewH=frame.height()>0?frame.height():decor.getHeight();
        float scaleX=1f, scaleY=1f;
        if(bufferWidth>0 && bufferHeight>0 && viewW>0 && viewH>0) {
            scaleX=(float)viewW/bufferWidth;
            scaleY=(float)viewH/bufferHeight;
            // A buffer that already fills the view needs no transform; rounding
            // noise must not crop a pixel row.
            if(Math.abs(scaleX-1f)<0.01f) scaleX=1f;
            if(Math.abs(scaleY-1f)<0.01f) scaleY=1f;
        }
        activeView.setScaleX(scaleX);
        activeView.setScaleY(scaleY);
    }
    @Override public void surfaceCreated(SurfaceHolder holder) {if(holder==activeSurface)surfaces.put(holder,new SurfaceBinding());}
    @Override public void surfaceChanged(SurfaceHolder holder,int format,int width,int height) {
        if(!playing || holder!=activeSurface) return;
        // Cap the render buffer only when a ceiling is configured. Capping with
        // setFixedSize shrinks the composited layer along with the target, so a
        // capped buffer needs a matching view scale; the default renders at the
        // view's own resolution instead.
        int max=Math.max(width,height);
        if(RENDER_LONG_EDGE_CAP>0 && max>RENDER_LONG_EDGE_CAP){
            int cw=(int)Math.round(width*(double)RENDER_LONG_EDGE_CAP/max);int ch=(int)Math.round(height*(double)RENDER_LONG_EDGE_CAP/max);
            holder.setFixedSize(cw-(cw&1),ch-(ch&1));
            // Remember the buffer size actually in use.
            bufferWidth=cw-(cw&1);bufferHeight=ch-(ch&1);
            return;
        }
        bufferWidth=width;bufferHeight=height;
        applyBufferScale();
        SurfaceBinding binding=surfaces.get(holder);
        if(binding==null) {binding=new SurfaceBinding();surfaces.put(holder,binding);}
        if(session==0) {
            String saves=saveDirFor(game);
            File extSave=externalSaveDirFor(game);
            JSONObject startReq=object("game",game,"state_dir",saves,"nls",selectedNls);
            if(extSave!=null) {
                int migrated=migrateInternalSavesOnce(game,extSave);
                try { startReq.put("save_dir",extSave.getAbsolutePath()); } catch(JSONException ignored) {}
                android.util.Log.i("CrySirror","External SaveData enabled: "+extSave.getAbsolutePath()+" (migrated="+migrated+")");
            } else if(isExternalSaveRedirectEnabled() && !isAppOwnedPath(game)) {
                android.util.Log.w("CrySirror","External SaveData unavailable/not writable for "+game+"; falling back to internal "+saves);
            }
            if(isUnlockGalleryLogsEnabled()) {
                try { startReq.put("unlock_gallery_logs",true); } catch(JSONException ignored) {}
                android.util.Log.i("CrySirror","In-memory gallery log unlock enabled (saves untouched)");
            }
            if(isOverlayPcSystemDataEnabled()) {
                try { startReq.put("overlay_pc_system_data",true); } catch(JSONException ignored) {}
                android.util.Log.i("CrySirror","In-memory PC SystemData overlay enabled (pcsavedata/SystemData.dat; saves untouched)");
            }
            JSONObject r=parse(Native.start(startReq.toString(),holder.getSurface(),width,height));
            session=r.optLong("session",0);binding.session=session;binding.generation=r.optLong("surface_generation",0);
            if(r.has("error"))setStatus(r.optString("error"));
            command(object("op","pause","paused",!resumed));
            retainSession();
        } else if(binding.generation==0) {
            JSONObject r=parse(Native.attach(session,holder.getSurface(),width,height));
            binding.session=session;binding.generation=r.optLong("surface_generation",0);
            if(r.has("error"))setStatus(r.optString("error"));
        } else command(object("op","resize","width",width,"height",height));
    }
    @Override public void surfaceDestroyed(SurfaceHolder holder) {
        SurfaceBinding binding=surfaces.remove(holder);
        if(holder==activeSurface)down=0;
        if(binding!=null && binding.session!=0 && binding.session==session && binding.generation!=0) {
            JSONObject r=parse(Native.detach(binding.session,binding.generation));
            if(r.has("error") && holder==activeSurface)setStatus(r.optString("error"));
        }
    }
    void stop() {
        // Clear the Java handle first: callbacks caused by removing the view
        // cannot detach/destroy a subsequently selected game.
        long old=session;session=0;activeSurface=null;activeView=null;bufferWidth=0;bufferHeight=0;down=0;lastReportedUnderrun=0;
        main.removeCallbacks(syncKeyboard);
        // Drop the input-method bridge with the session that owned it.
        if(inputField!=null) {
            android.view.inputmethod.InputMethodManager ime=
                (android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE);
            if(ime!=null)ime.hideSoftInputFromWindow(inputField.getWindowToken(),0);
        }
        inputField=null;inputShown=false;inputCommitted=false;batchEditDepth=0;
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        boolean transferred=retainedProcessSession!=null && retainedProcessSession.id==old && sessionOwner.get()!=this;
        if(old!=0 && !transferred)Native.destroy(old);
        if(!transferred && retainedProcessSession!=null && retainedProcessSession.id==old)retainedProcessSession=null;
    }
    long keyMask(int key) {
        switch(key) {
        case KeyEvent.KEYCODE_ENTER:return 1;case KeyEvent.KEYCODE_SPACE:return 2;
        case KeyEvent.KEYCODE_DPAD_LEFT:return 1L<<2;case KeyEvent.KEYCODE_DPAD_RIGHT:return 1L<<3;
        case KeyEvent.KEYCODE_DPAD_UP:return 1L<<4;case KeyEvent.KEYCODE_DPAD_DOWN:return 1L<<5;
        case KeyEvent.KEYCODE_TAB:return 1L<<6;case KeyEvent.KEYCODE_SHIFT_LEFT:case KeyEvent.KEYCODE_SHIFT_RIGHT:return 1L<<11;
        case KeyEvent.KEYCODE_CTRL_LEFT:case KeyEvent.KEYCODE_CTRL_RIGHT:return 1L<<12;
        case KeyEvent.KEYCODE_ESCAPE:return 1L<<19;
        case KeyEvent.KEYCODE_DEL:return 1L<<20;default:return 0;
        }
    }
    @Override public boolean onKeyDown(int key,KeyEvent event) {
        long mask=keyMask(key);if(playing && mask!=0) {down|=mask;command(object("op","input","x",px,"y",py,"down",down));return true;}return super.onKeyDown(key,event);
    }
    @Override public boolean onKeyUp(int key,KeyEvent event) {
        long mask=keyMask(key);if(playing && mask!=0) {down&=~mask;command(object("op","input","x",px,"y",py,"down",down));return true;}return super.onKeyUp(key,event);
    }
    @Override protected void onPause() {resumed=false;down=0;command(object("op","pause","paused",true));super.onPause();}
    @Override protected void onResume() {super.onResume();resumed=true;command(object("op","pause","paused",false));applySystemBars();}
    @Override public Object onRetainNonConfigurationInstance() {
        retainSession();return new RetainedSession(session,game,selectedNls,playing);
    }
    @Override protected void onDestroy() {
        main.removeCallbacks(poll);
        main.removeCallbacks(syncKeyboard);
        for(SurfaceBinding binding:new java.util.ArrayList<>(surfaces.values())) {
            if(binding.session==session && binding.generation!=0)Native.detach(binding.session,binding.generation);
        }
        surfaces.clear();activeSurface=null;
        if(isFinishing())stop();else retainSession();
        io.shutdownNow();super.onDestroy();
    }
    @Override public void onBackPressed() {
        if(!playing) {super.onBackPressed();return;}
        // Single back: in-game menu (native bit 17). Double back within the
        // window returns to the library and releases the session cleanly.
        long now=System.currentTimeMillis();
        if(now-lastBackTap<650) {
            lastBackTap=0;
            library();
            return;
        }
        lastBackTap=now;
        command(object("op","input","x",px,"y",py,"down",1L<<17));
        command(object("op","input","x",px,"y",py,"down",0));
    }
    @Override protected void onActivityResult(int request,int result,Intent data) {
        super.onActivityResult(request,result,data);
        if(request!=1 || result!=RESULT_OK || data==null || data.getData()==null)return;
        Uri tree=data.getData();importing=true;if(playButton!=null)playButton.setEnabled(false);if(importButton!=null)importButton.setEnabled(false);status.setText("Opening game folder…");
        io.execute(()-> {
            // Preferred path: keep the game where it is. Copying multi-gigabyte
            // archives into app storage filled the device and made every import
            // duplicate the whole game, so resolve the SAF tree to a real
            // filesystem path and persist read access to it instead.
            String direct=directPath(tree);
            if(direct!=null) {
                try {
                    getContentResolver().takePersistableUriPermission(tree,Intent.FLAG_GRANT_READ_URI_PERMISSION);
                } catch(Exception ignored) {
                    // Some providers (SdcardFS trees) grant implicitly; the path
                    // is still readable if the app holds storage permission.
                }
                final String label=importedFolderName(tree);
                main.post(()-> {
                    importing=false;
                    game=direct;
                    getPreferences(0).edit().putString("game",game).apply();
                    registerPath(direct);
                    rememberLabel(direct,label);
                    if(!isDestroyed()&&!isFinishing()) {library();status.setText("Using "+direct+" (no copy).");}
                });
                return;
            }
            // Fallback: a provider that exposes no path (a cloud or MTP tree).
            // Copy only then, because the engine reads ordinary files.
            File destination=new File(getFilesDir(),"games/"+UUID.randomUUID());
            try {
                importFiles=0;importBytes=0;
                importTree(tree,DocumentsContract.getTreeDocumentId(tree),destination,0);
                final String imported=destination.getAbsolutePath();
                rememberLabel(imported,importedFolderName(tree));
                main.post(()-> {
                    importing=false;
                    game=imported;
                    getPreferences(0).edit().putString("game",game).apply();
                    if(!isDestroyed()&&!isFinishing())library();
                });
            } catch(Exception e) {removeImport(destination);main.post(()-> {importing=false;if(!isDestroyed()&&!isFinishing()) {library();status.setText("Import failed: "+e.getMessage());}});}
        });
    }
    /// The real filesystem path behind a SAF tree, or null when the provider has
    /// none. Android exposes picked folders as `primary:<relative>` for the
    /// shared volume and `<volume-id>:<relative>` for a removable one.
    String directPath(Uri tree) {
        try {
            if(!"com.android.externalstorage.documents".equals(tree.getAuthority()))return null;
            String id=DocumentsContract.getTreeDocumentId(tree);
            int colon=id.indexOf(':');
            if(colon<0)return null;
            String volume=id.substring(0,colon),relative=id.substring(colon+1);
            if(volume.isEmpty() || volume.contains("/") || volume.contains("\\") || volume.contains(".."))return null;
            String root;
            if(volume.equalsIgnoreCase("primary")) root=android.os.Environment.getExternalStorageDirectory().getAbsolutePath();
            else if(volume.equalsIgnoreCase("home")) return null;
            else root="/storage/"+volume;
            File target=relative.isEmpty()?new File(root):new File(root,relative);
            // Only report a path the engine can actually open.
            if(!target.isDirectory() || !target.canRead())return null;
            File[] probe=target.listFiles();
            if(probe==null || probe.length==0)return null;
            return target.getAbsolutePath();
        } catch(Exception e) {return null;}
    }
    // SAF documents are opaque URIs, not filesystem paths. Import through the
    // provider, keep original bytes/names and give Rust an app-owned capability root.
    void removeImport(File file) {
        File[] children=file.listFiles();if(children!=null)for(File child:children)removeImport(child);
        file.delete();
    }
    void importTree(Uri tree,String id,File destination,int depth) throws Exception {
        if(Thread.currentThread().isInterrupted())throw new IOException("Import cancelled");
        if(depth>64)throw new IOException("Folder depth limit");
        if(!destination.mkdirs() && !destination.isDirectory())throw new IOException("Create game folder");
        Uri children=DocumentsContract.buildChildDocumentsUriUsingTree(tree,id);
        try(Cursor c=getContentResolver().query(children,new String[]{DocumentsContract.Document.COLUMN_DOCUMENT_ID,DocumentsContract.Document.COLUMN_DISPLAY_NAME,DocumentsContract.Document.COLUMN_MIME_TYPE},null,null,null)) {
            if(c==null)throw new IOException("Read game folder");
            while(c.moveToNext()) {
                if(++importFiles>200000)throw new IOException("File count limit");
                String child=c.getString(0),name=c.getString(1),mime=c.getString(2);
                if(name==null || name.isEmpty() || name.equals(".") || name.equals("..") || name.contains("/") || name.contains("\\") || name.indexOf(0)>=0)throw new IOException("Invalid filename");
                File target=new File(destination,name);if(target.exists())throw new IOException("Duplicate filename: "+name);
                if(DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) {importTree(tree,child,target,depth+1);continue;}
                Uri uri=DocumentsContract.buildDocumentUriUsingTree(tree,child);
                try(InputStream in=getContentResolver().openInputStream(uri);OutputStream out=new FileOutputStream(target)) {
                    if(in==null)throw new IOException("Cannot read "+name);
                    byte[] buffer=new byte[131072];int n;
                    while((n=in.read(buffer))!=-1) {if(Thread.currentThread().isInterrupted())throw new IOException("Import cancelled");importBytes+=n;if(importBytes>32L*1024*1024*1024)throw new IOException("Import exceeds 32 GiB");out.write(buffer,0,n);}
                }
            }
        }
    }
}
