// SPDX-License-Identifier: MPL-2.0
// Android shell for the retained session player. Combines upstream's cover-flow
// library, touch gamepad and play controls with full-storage in-place access,
// legacy library/save compatibility, external SaveData/ redirection, and
// in-memory gallery/PC SystemData options.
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
import android.view.inputmethod.EditorInfo;
import android.view.*;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.util.UUID;
import java.util.concurrent.Executors;

public final class MainActivity extends Activity implements SurfaceHolder.Callback {
    private final Handler main = new Handler(Looper.getMainLooper());
    private final java.util.concurrent.ExecutorService io = Executors.newSingleThreadExecutor();
    private TextView status;
    private MobileControllers controllers;
    private TouchGamepad touchPad;
    private PlayControls playControls;
    private GameLibrary home;
    private final java.util.List<String> encodings = new java.util.ArrayList<>();
    private EditText inputField;
    private boolean inputCommitted, inputShown;
    private int batchEditDepth;
    private String game;
    private long session;
    private long probeGeneration;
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
    private int importFiles;
    private long importBytes;
    private long down;
    private float px, py;
    private long lastBackTap;
    private long lastReportedUnderrun;
    /// Render-surface long-edge ceiling. 0 disables the cap and renders at the
    /// view's full resolution.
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
            long underrun = r.optLong("output_underrun", -1);
            if (underrun >= 0 && underrun != lastReportedUnderrun) {
                android.util.Log.i("CrySirrorPerf", "output_underrun=" + underrun + " (+" + (underrun - lastReportedUnderrun) + ") queued=" + r.optLong("output_queued", -1) + " frames=" + r.optLong("frames", -1));
                lastReportedUnderrun = underrun;
            }
            syncSoftKeyboard();
        }
        main.postDelayed(this,250);
    }};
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
        if (inputField == null || session == 0 || !resumed || !hasWindowFocus() || (controllers!=null && controllers.visible())) return;
        JSONObject r = command(object("op","text_input_state"));
        boolean wanted = r.optBoolean("wanted", false) || r.optLong("wanted", 0) > 0;
        boolean focused = r.optBoolean("focused", false);
        if (focused && (wanted || !inputShown)) {
            inputShown = true;
            // A repeated tap can reopen the IME while it still owns a composing span.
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
    JSONObject mobileCommand(JSONObject request) {return parse(Native.command(session,request.toString()));}
    void inputError(String error) {if(status!=null)setStatus(error);}
    boolean isPlaying() {return playing;}
    boolean isTextEditing() {return inputShown;}
    void prepareInputSettings() {if(touchPad!=null)touchPad.cancelTouches();down=0;hideSoftKeyboard();}
    void finishInputSettings() {down=0;if(touchPad!=null)touchPad.mouse.sync();syncSoftKeyboard();}
    JSONObject command(JSONObject request) {
        if(controllers!=null && request.optString("op").equals("input"))
            return controllers.request("pointer","x",request.optDouble("x",px),"y",request.optDouble("y",py),"down",request.optLong("down"));
        if(controllers!=null && controllers.visible() && (request.optString("op").equals("text")||request.optString("op").equals("backspace")))return new JSONObject();
        return session==0 ? new JSONObject() : parse(Native.command(session,request.toString()));
    }
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            WindowManager.LayoutParams attributes = getWindow().getAttributes();
            attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(attributes);
        }
        controllers=new MobileControllers(this);
        migrateLegacyLibraryPaths();
        game=getPreferences(0).getString("game",null);
        requestStorageAccess();
        JSONObject init=parse(Native.initialize(getApplicationContext()));
        RetainedSession retained=(RetainedSession)getLastNonConfigurationInstance();
        if(retained==null)retained=retainedProcessSession;
        sessionOwner=new java.lang.ref.WeakReference<>(this);
        if(retained!=null && retained.playing && retained.id!=0) {
            game=retained.game;selectedNls=retained.nls;session=retained.id;showPlayer();
        } else library();
        if(init.has("error"))setStatus(init.optString("error"));main.post(poll);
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
    /// Preserve in-place paths stored under the previous newline-delimited
    /// `paths` preference by merging them into upstream's `library` set.
    java.util.List<String> legacyRegisteredPaths() {
        java.util.List<String> out=new java.util.ArrayList<>();
        String stored=getPreferences(0).getString("paths","");
        if(stored==null || stored.isEmpty())return out;
        for(String line:stored.split("\n")) {
            String path=line.trim();
            if(!path.isEmpty() && !out.contains(path)) out.add(path);
        }
        return out;
    }
    void migrateLegacyLibraryPaths() {
        java.util.List<String> legacy=legacyRegisteredPaths();
        if(legacy.isEmpty())return;
        java.util.Set<String> current=new java.util.HashSet<>(getPreferences(0).getStringSet("library",java.util.Collections.emptySet()));
        if(current.addAll(legacy)) {
            getPreferences(0).edit().putStringSet("library",current).apply();
        }
    }
    void syncLegacyPath(String path,boolean add) {
        if(path==null)return;
        java.util.List<String> paths=legacyRegisteredPaths();
        boolean changed;
        if(add) {
            changed=!paths.contains(path) && paths.add(path);
        } else {
            changed=paths.remove(path);
        }
        if(changed) {
            getPreferences(0).edit().putString("paths",String.join("\n",paths)).apply();
        }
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
        if (!isExternalSaveRedirectEnabled() || gamePath == null || gamePath.startsWith("content://") || isAppOwnedPath(gamePath)) {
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
        File internalRoot = stateDirectory(gamePath);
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
    Button button(LinearLayout root,String title,Runnable run) {
        Button b=new Button(this);b.setText(title);b.setOnClickListener(v->run.run());root.addView(b);return b;
    }
    void library() {
        stop();
        playing=false;
        applySystemBars();
        ++probeGeneration;
        java.util.List<String> paths=new java.util.ArrayList<>(installedPaths());
        if(game!=null && !paths.contains(game)) game=null;
        if(game==null && !paths.isEmpty()) game=paths.get(0);
        home=new GameLibrary(this,paths,game,io,getPreferences(0).getBoolean("library.list",false),
            getPreferences(0).getBoolean("library.reduceMotion",false),importing);
        status=home.status;
        setContentView(home);
        if(importing) status.setText("Opening game folder…");
        else if(game!=null) probe(game,false);
    }
    void openGameFolder() {
        if(importing || playing) return;
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION),1);
    }
    String libraryTitle(String path) {
        File dir=new File(path);
        if(isAppOwnedPath(path)) {
            File labelFile=new File(dir,".crysirror-label");
            if(labelFile.isFile()) {
                try(java.io.BufferedReader r=new java.io.BufferedReader(new java.io.FileReader(labelFile))) {
                    String line=r.readLine();
                    if(line!=null && !line.trim().isEmpty()) return line.trim();
                } catch(Exception ignored) {}
            }
        }
        String label=getPreferences(0).getString("label:"+path,"");
        if(label!=null && !label.trim().isEmpty()) return label.trim();
        String name=dir.getName();
        return name.matches("[0-9a-fA-F-]{36}")?name.substring(0,8):name;
    }
    void rememberLabel(String path,String title) {
        if(path==null || title==null || title.trim().isEmpty())return;
        String trimmed=title.trim();
        getPreferences(0).edit().putString("label:"+path,trimmed).apply();
        if(isAppOwnedPath(path)) {
            try(java.io.FileWriter w=new java.io.FileWriter(new File(path,".crysirror-label"))) {w.write(trimmed);} catch(Exception ignored) {}
        }
    }
    /// Remove an entry from the library. App-owned copies free their bytes;
    /// in-place folders are only forgotten, never deleted.
    void removeLibraryGame(String path) {
        if(path==null || importing)return;
        if(isAppOwnedPath(path)) removeImport(new File(path));
        syncLegacyPath(path,false);
        java.util.Set<String> paths=new java.util.HashSet<>(getPreferences(0).getStringSet("library",java.util.Collections.emptySet()));
        paths.remove(path);
        android.content.SharedPreferences.Editor ed=getPreferences(0).edit()
            .putStringSet("library",paths)
            .remove("label:"+path);
        if(path.equals(game)) {
            game=null;
            ed.remove("game");
        }
        ed.apply();
        if(!playing) library();
    }
    void selectLibraryGame(String path,boolean autoplay) {
        if(importing || playing)return;
        if(path.equals(game) && home.play.isEnabled()) {
            if(autoplay) play();
            return;
        }
        game=path;
        getPreferences(0).edit().putString("game",path).apply();
        probe(path,autoplay);
    }
    void librarySettings() {
        if(importing)return;
        LinearLayout settings=new LinearLayout(this);
        settings.setOrientation(LinearLayout.VERTICAL);
        int pad=Math.round(24*getResources().getDisplayMetrics().density);
        settings.setPadding(pad,pad,pad,pad);
        ScrollView scroll = new ScrollView(this);
        scroll.addView(settings);
        Spinner encoding = new Spinner(this);
        if(encodings.size()>1) {
            TextView text=new TextView(this);
            text.setText("Text encoding");
            settings.addView(text);
            encoding.setAdapter(new ArrayAdapter<>(this,android.R.layout.simple_spinner_dropdown_item,
                new java.util.ArrayList<>(encodings)));
            encoding.setSelection(Math.max(0,encodings.indexOf(selectedNls)));
            settings.addView(encoding);
        }
        int minRow=Math.round(56*getResources().getDisplayMetrics().density);
        Switch list=new Switch(this);
        list.setText("Use accessible list");
        list.setMinHeight(minRow);
        list.setChecked(getPreferences(0).getBoolean("library.list",false));
        settings.addView(list);
        Switch motion=new Switch(this);
        motion.setText("Reduce cover motion");
        motion.setMinHeight(minRow);
        motion.setChecked(getPreferences(0).getBoolean("library.reduceMotion",false));
        settings.addView(motion);
        Switch saveRedirect=new Switch(this);
        saveRedirect.setText("Save to game SaveData/ folder");
        saveRedirect.setMinHeight(minRow);
        saveRedirect.setChecked(isExternalSaveRedirectEnabled());
        settings.addView(saveRedirect);
        Switch galleryUnlock=new Switch(this);
        galleryUnlock.setText("Unlock CG/Scene logs (in-memory only)");
        galleryUnlock.setMinHeight(minRow);
        galleryUnlock.setChecked(isUnlockGalleryLogsEnabled());
        settings.addView(galleryUnlock);
        Switch pcSystemDataOverlay=new Switch(this);
        pcSystemDataOverlay.setText("Overlay pcsavedata/SystemData.dat (in-memory only)");
        pcSystemDataOverlay.setMinHeight(minRow);
        pcSystemDataOverlay.setChecked(isOverlayPcSystemDataEnabled());
        settings.addView(pcSystemDataOverlay);
        button(settings,"Controllers and keyboard",()->controllers.show());
        android.app.AlertDialog[] dialogRef = new android.app.AlertDialog[1];
        if(game!=null) {
            final String target=game;
            final boolean appOwned=isAppOwnedPath(target);
            button(settings,appOwned?"Delete selected imported game":"Remove selected game from library",()-> {
                if(dialogRef[0]!=null) dialogRef[0].dismiss();
                removeLibraryGame(target);
            });
        }
        dialogRef[0] = new android.app.AlertDialog.Builder(this).setTitle("Settings").setView(scroll)
            .setPositiveButton("Done",(d,w)->{
                if(encoding.getSelectedItem()!=null && game!=null)
                    getPreferences(0).edit().putString("encoding:"+game,encoding.getSelectedItem().toString()).apply();
                setExternalSaveRedirectEnabled(saveRedirect.isChecked());
                setUnlockGalleryLogsEnabled(galleryUnlock.isChecked());
                setOverlayPcSystemDataEnabled(pcSystemDataOverlay.isChecked());
                getPreferences(0).edit().putBoolean("library.list",list.isChecked())
                    .putBoolean("library.reduceMotion",motion.isChecked()).apply();
                if(!playing)library();
            }).setNegativeButton("Cancel",null).show();
    }
    void probe(String path,boolean autoplay) {
        final long request=++probeGeneration;
        home.select(path);
        status.setText("Detecting engine…");
        encodings.clear();
        selectedNls="auto";
        io.execute(()-> {
            JSONObject info=parse(Native.probe(path));
            main.post(()-> {
                if(request!=probeGeneration || playing || importing || isFinishing() || isDestroyed() || !path.equals(game))return;
                if(info.has("error")) {home.probeError(info.optString("error"));return;}
                encodings.add("auto");
                JSONArray options=info.optJSONArray("nls_options");
                if(options!=null) for(int i=0;i<options.length();i++)encodings.add(options.optString(i));
                String saved=getPreferences(0).getString("encoding:"+path,"auto");
                if(encodings.contains(saved)) selectedNls=saved;
                String title=info.optString("title");
                rememberLabel(path,title);
                home.detected(path,title,info.optString("engine"));
                if(autoplay) play();
            });
        });
    }
    String selectedNls="auto";
    void play() {
        if(importing || playing || game==null || !home.play.isEnabled())return;
        showPlayer();
    }
    void showPlayer() {
        playing=true;home=null;surfaces.clear();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        applySystemBars();
        FrameLayout stage = new FrameLayout(this);
        stage.setBackgroundColor(0xff000000);
        status=new TextView(this);
        status.setTextColor(0xffffffff);
        status.setShadowLayer(5,0,1,0xff000000);
        status.setGravity(Gravity.CENTER);
        setStatus("Loading…");
        SurfaceView view = new SurfaceView(this);
        activeView=view;
        stage.addView(view);
        activeSurface=view.getHolder();
        activeSurface.addCallback(this);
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
                // InputConnection can finish applying its composing spans after
                // this callback. Inspect them once the current IME call returns.
                EditText editor = inputField;
                editor.post(() -> { if (inputField == editor) flushCommittedInput(); });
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
        stage.addView(inputField,new FrameLayout.LayoutParams(1,1));
        TouchGamepad pad = new TouchGamepad(this,controllers,(x,y,pressed)-> {
            if (!playing || view.getHolder()!=activeSurface) return;
            android.graphics.Rect frame=view.getHolder().getSurfaceFrame();
            if (view.getWidth()<=0 || view.getHeight()<=0 || frame.isEmpty()) return;
            px=x*frame.width()/view.getWidth();
            py=y*frame.height()/view.getHeight();
            if (!Float.isFinite(px) || !Float.isFinite(py)) return;
            if (pressed && down==0 && inputShown) flushAllInput();
            down=pressed ? 1L<<16 : 0;
            command(object("op","input","x",px,"y",py,"down",down));
            if (!pressed && inputShown) {
                main.removeCallbacks(syncKeyboard);
                main.postDelayed(syncKeyboard, 40);
            }
        });
        touchPad = pad;
        stage.addView(pad);
        view.setOnTouchListener((v,event)-> playing && view.getHolder()==activeSurface && pad.route(event));
        stage.addView(status,new FrameLayout.LayoutParams(-1,-2,Gravity.TOP));
        String modeKey="touch.mouse:"+game;
        pad.setMouse(getPreferences(0).getBoolean(modeKey,false));
        pad.setShown(getPreferences(0).getBoolean("touch.gamepad",false));
        playControls=new PlayControls(this,libraryTitle(game),pad,new PlayControls.Actions(){
            public void mouse(boolean value) {
                pad.setMouse(value);
                getPreferences(0).edit().putBoolean(modeKey,value).apply();
            }
            public void gamepad(boolean value) {
                boolean shown=pad.setShown(value);
                getPreferences(0).edit().putBoolean("touch.gamepad",shown).apply();
            }
            public void menu() {
                command(object("op","input","x",px,"y",py,"down",1L<<17));
                command(object("op","input","x",px,"y",py,"down",0));
            }
            public void settings() {controllers.show();}
            public void close() {command(object("op","close"));}
            public void library() {MainActivity.this.library();}
        });
        playControls.install(stage);
        setContentView(stage);
    }
    void applySystemBars() {
        View decor=getWindow().getDecorView();
        if(Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            getWindow().setDecorFitsSystemWindows(false);
            WindowInsetsController controller=getWindow().getInsetsController();
            if(controller!=null) {
                controller.hide(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            int flags=View.SYSTEM_UI_FLAG_LAYOUT_STABLE|View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION|View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN;
            flags|=View.SYSTEM_UI_FLAG_HIDE_NAVIGATION|View.SYSTEM_UI_FLAG_FULLSCREEN|View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
            decor.setSystemUiVisibility(flags);
        }
    }
    @Override public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (!hasFocus && touchPad!=null) touchPad.cancelTouches();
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
            if(Math.abs(scaleX-1f)<0.01f) scaleX=1f;
            if(Math.abs(scaleY-1f)<0.01f) scaleY=1f;
        }
        activeView.setScaleX(scaleX);
        activeView.setScaleY(scaleY);
    }
    @Override public void surfaceCreated(SurfaceHolder holder) {if(holder==activeSurface)surfaces.put(holder,new SurfaceBinding());}
    @Override public void surfaceChanged(SurfaceHolder holder,int format,int width,int height) {
        if(!playing || holder!=activeSurface) return;
        int max=Math.max(width,height);
        if(RENDER_LONG_EDGE_CAP>0 && max>RENDER_LONG_EDGE_CAP) {
            int cw=(int)Math.round(width*(double)RENDER_LONG_EDGE_CAP/max);
            int ch=(int)Math.round(height*(double)RENDER_LONG_EDGE_CAP/max);
            holder.setFixedSize(cw-(cw&1),ch-(ch&1));
            bufferWidth=cw-(cw&1);bufferHeight=ch-(ch&1);
            return;
        }
        bufferWidth=width;bufferHeight=height;
        applyBufferScale();
        SurfaceBinding binding=surfaces.get(holder);
        if(binding==null) {binding=new SurfaceBinding();surfaces.put(holder,binding);}
        if(session==0) {
            String saves=stateDirectory(game).getAbsolutePath();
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
        if (touchPad!=null) touchPad.mouse.surface(width,height);
    }
    @Override public void surfaceDestroyed(SurfaceHolder holder) {
        SurfaceBinding binding=surfaces.remove(holder);
        if(holder==activeSurface) {if(touchPad!=null)touchPad.cancelTouches();down=0;}
        if(binding!=null && binding.session!=0 && binding.session==session && binding.generation!=0) {
            JSONObject r=parse(Native.detach(binding.session,binding.generation));
            if(r.has("error") && holder==activeSurface)setStatus(r.optString("error"));
        }
    }
    void stop() {
        if(playControls!=null){playControls.dismiss();playControls=null;}
        if (touchPad!=null) {touchPad.setMouse(false);touchPad.setShown(false);touchPad=null;}
        if(controllers!=null)controllers.request("reset");
        // Clear the Java handle first: callbacks caused by removing the view
        // cannot detach/destroy a subsequently selected game.
        long old=session;session=0;activeSurface=null;activeView=null;bufferWidth=0;bufferHeight=0;down=0;lastReportedUnderrun=0;
        main.removeCallbacks(syncKeyboard);
        hideSoftKeyboard();inputField=null;inputShown=false;inputCommitted=false;batchEditDepth=0;
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        surfaces.clear();
        boolean transferred=retainedProcessSession!=null && retainedProcessSession.id==old && sessionOwner.get()!=this;
        if(old!=0 && !transferred)Native.destroy(old);
        if(!transferred && retainedProcessSession!=null && retainedProcessSession.id==old)retainedProcessSession=null;
    }
    // Android key codes mapped to the existing engine logical key mask.
    long keyMask(int key) {
        switch(key) {
        case 66:return 1L<<0;
        case 160:return 1L<<0;
        case 62:return 1L<<1;
        case 21:return 1L<<2;
        case 22:return 1L<<3;
        case 19:return 1L<<4;
        case 20:return 1L<<5;
        case 61:return 1L<<6;
        case 51:return 1L<<7;
        case 29:return 1L<<8;
        case 47:return 1L<<9;
        case 32:return 1L<<10;
        case 59:return 1L<<11;
        case 60:return 1L<<11;
        case 113:return 1L<<12;
        case 114:return 1L<<12;
        case 33:return 1L<<13;
        case 45:return 1L<<14;
        case 34:return 1L<<15;
        case 46:return 1L<<18;
        case 111:return 1L<<19;
        case 67:return 1L<<20;
        case 122:return 1L<<21;
        case 123:return 1L<<22;
        case 92:return 1L<<23;
        case 93:return 1L<<24;
        case 31:return 1L<<49;
        case 40:return 1L<<50;
        case 54:return 1L<<52;
        case 124:return 1L<<53;
        case 57:return 1L<<54;
        case 58:return 1L<<54;
        case 112:return 1L<<55;
        case 36:return 1L<<56;
        case 37:return 1L<<57;
        case 38:return 1L<<58;
        case 41:return 1L<<59;
        case 50:return 1L<<60;
        case 48:return 1L<<61;
        case 30:return 1L<<62;
        case 42:return 1L<<63;
        case 7:return 1L<<25;
        case 144:return 1L<<25;
        case 8:return 1L<<26;
        case 145:return 1L<<26;
        case 9:return 1L<<27;
        case 146:return 1L<<27;
        case 10:return 1L<<28;
        case 147:return 1L<<28;
        case 11:return 1L<<29;
        case 148:return 1L<<29;
        case 12:return 1L<<30;
        case 149:return 1L<<30;
        case 13:return 1L<<31;
        case 150:return 1L<<31;
        case 14:return 1L<<32;
        case 151:return 1L<<32;
        case 15:return 1L<<33;
        case 152:return 1L<<33;
        case 16:return 1L<<34;
        case 153:return 1L<<34;
        case 131:return 1L<<35;
        case 132:return 1L<<36;
        case 133:return 1L<<37;
        case 134:return 1L<<38;
        case 135:return 1L<<39;
        case 136:return 1L<<40;
        case 137:return 1L<<41;
        case 138:return 1L<<42;
        case 139:return 1L<<43;
        case 140:return 1L<<44;
        case 141:return 1L<<45;
        case 142:return 1L<<46;
        default:return 0;
        }
    }
    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        if(home!=null && !importing && !controllers.visible() && event.getAction()==KeyEvent.ACTION_DOWN) {
            int key=event.getKeyCode();
            if(home.navigate(key)) return true;
            if(key==KeyEvent.KEYCODE_BUTTON_A && event.getRepeatCount()==0 && home.play.isEnabled())
                return home.play.performClick();
        }
        return controllers!=null && controllers.key(event) || super.dispatchKeyEvent(event);
    }
    @Override public boolean dispatchGenericMotionEvent(MotionEvent event) {
        return controllers!=null && controllers.motion(event) || super.dispatchGenericMotionEvent(event);
    }
    @Override protected void onPause() {if(touchPad!=null)touchPad.cancelTouches();resumed=false;down=0;if(controllers!=null)controllers.pause();command(object("op","pause","paused",true));super.onPause();}
    @Override protected void onResume() {super.onResume();resumed=true;command(object("op","pause","paused",false));applySystemBars();if(controllers!=null)controllers.resume();if(touchPad!=null)touchPad.mouse.sync();}
    @Override public Object onRetainNonConfigurationInstance() {
        retainSession();return new RetainedSession(session,game,selectedNls,playing);
    }
    @Override protected void onDestroy() {
        if(playControls!=null)playControls.dismiss();
        if(controllers!=null)controllers.destroy();
        main.removeCallbacks(poll);
        main.removeCallbacks(syncKeyboard);
        for(SurfaceBinding binding:new java.util.ArrayList<>(surfaces.values())) {
            if(binding.session==session && binding.generation!=0)Native.detach(binding.session,binding.generation);
        }
        surfaces.clear();activeSurface=null;activeView=null;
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
        Uri tree=data.getData();importing=true;++probeGeneration;
        if(home!=null){home.ready(false);home.add.setEnabled(false);}
        setStatus("Opening game folder…");
        File destination=new File(getFilesDir(),"importing/"+UUID.randomUUID());
        io.execute(()-> {
            try {
                String existing=getPreferences(0).getString("tree:"+tree,null);
                if(existing!=null && new File(existing).isDirectory() && new File(getFilesDir(),"games").equals(new File(existing).getParentFile())) {
                    main.post(()->acceptFolder(tree,existing));return;
                }
                // With scoped storage the directory can look readable while
                // non-media files (including the archive) are filtered out.
                boolean scoped = android.os.Build.VERSION.SDK_INT >= 30
                    && !android.os.Environment.isExternalStorageManager();
                String direct = scoped ? null : directPath(tree);
                if(direct!=null) {
                    // A readable game that fails detection will fail again after a full copy.
                    JSONObject probeResult=parse(Native.probe(direct));
                    if(probeResult.has("error")) throw new IOException(probeResult.optString("error","Game probe failed"));
                    try {
                        getContentResolver().takePersistableUriPermission(tree,Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    } catch(Exception ignored) {}
                    main.post(()->acceptFolder(tree,direct));return;
                }
                // A durable tree grant can be reopened after process death. Transient
                // grants still need the app-owned import for future sessions.
                boolean persist = (data.getFlags() & Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION) != 0;
                if (persist) {
                    try {
                        getContentResolver().takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    } catch (SecurityException unavailable) {
                        persist = false;
                    }
                }
                if (persist) {
                    String uri = tree.toString();
                    JSONObject resultInfo = parse(Native.probe(uri));
                    if (resultInfo.has("error")) {
                        if (existing == null) {
                            try {
                                getContentResolver().releasePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                            } catch (SecurityException ignored) { }
                        }
                        throw new IOException(resultInfo.optString("error"));
                    }
                    main.post(() -> acceptFolder(tree, uri));
                    return;
                }
                main.post(()-> { if(importing && !isDestroyed() && !isFinishing()) setStatus("Importing game files…"); });
                importFiles=0;importBytes=0;
                importTree(tree,DocumentsContract.getTreeDocumentId(tree),destination,0);
                File ready=new File(getFilesDir(),"games/"+destination.getName());
                if(!ready.getParentFile().isDirectory() && !ready.getParentFile().mkdirs()) throw new IOException("Create library");
                if(!destination.renameTo(ready)) throw new IOException("Publish imported game");
                main.post(()->acceptFolder(tree,ready.getAbsolutePath()));
            } catch(Exception e) {removeImport(destination);main.post(()-> {importing=false;if(!isDestroyed()&&!isFinishing()) {library();setStatus("Import failed: "+e.getMessage());}});}
        });
    }
    String importedFolderName(Uri tree) {
        try {
            String id=DocumentsContract.getTreeDocumentId(tree);
            String tail=id.contains(":")?id.substring(id.lastIndexOf(':')+1):id;
            tail=tail.substring(tail.lastIndexOf('/')+1);
            return tail.isEmpty()?"":tail;
        } catch(Exception e) {return "";}
    }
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
            File canonicalRoot=new File(root).getCanonicalFile();
            target=target.getCanonicalFile();
            if (!target.toPath().startsWith(canonicalRoot.toPath())) return null;
            if(!target.isDirectory() || !target.canRead())return null;
            File[] probe=target.listFiles();
            if(probe==null || probe.length==0)return null;
            return target.getAbsolutePath();
        } catch(Exception e) {return null;}
    }
    // SAF documents are opaque URIs, not filesystem paths. Import through the
    // provider, keep original bytes/names and give Rust an app-owned capability root.
    java.util.Set<String> installedPaths() {
        java.util.Set<String> paths=new java.util.TreeSet<>(getPreferences(0).getStringSet("library",java.util.Collections.emptySet()));
        paths.addAll(legacyRegisteredPaths());
        File[] imports=new File(getFilesDir(),"games").listFiles(File::isDirectory);
        if(imports!=null) for(File dir:imports) paths.add(dir.getAbsolutePath());
        if(game!=null) paths.add(game);
        return paths;
    }
    /// Stable per-game internal state directory. Imported games retain their
    /// UUID; in-place folders keep the `<name>-<12-hex>` layout used by prior
    /// builds so existing device saves stay attached (falling back to upstream's
    /// `direct-<uuid>` if only that directory already exists).
    File stateDirectory(String path) {
        if (path.startsWith("content://")) path = getPreferences(0).getString("save-source:" + path, path);
        if (path.startsWith("content://")) {
            return new File(getFilesDir(), "saves/direct-" + UUID.nameUUIDFromBytes(path.getBytes(java.nio.charset.StandardCharsets.UTF_8)));
        }
        File folder=new File(path);
        if(new File(getFilesDir(),"games").equals(folder.getParentFile()) || isAppOwnedPath(path)) {
            String name=folder.getName();
            if(name.isEmpty() || name.equals(".") || name.equals("..")) name="game";
            return new File(getFilesDir(),"saves/"+name);
        }
        String name=folder.getName();
        if(name.isEmpty() || name.equals(".") || name.equals("..")) name="game";
        String suffix;
        try {
            byte[] digest=java.security.MessageDigest.getInstance("SHA-256")
                .digest(folder.getAbsolutePath().getBytes(java.nio.charset.StandardCharsets.UTF_8));
            StringBuilder hex=new StringBuilder(12);
            for(int i=0;i<6;i++) hex.append(String.format(java.util.Locale.US,"%02x",digest[i]&0xff));
            suffix=hex.toString();
        } catch(Exception e) {
            suffix=Integer.toHexString(folder.getAbsolutePath().hashCode());
        }
        File legacyDir=new File(getFilesDir(),"saves/"+name+"-"+suffix);
        File upstreamDir=new File(getFilesDir(),"saves/direct-"+UUID.nameUUIDFromBytes(path.getBytes(java.nio.charset.StandardCharsets.UTF_8)));
        if(!legacyDir.isDirectory() && upstreamDir.isDirectory()) return upstreamDir;
        return legacyDir;
    }
    void acceptFolder(Uri tree,String path) {
        java.util.Set<String> paths=new java.util.HashSet<>(getPreferences(0).getStringSet("library",java.util.Collections.emptySet()));
        String previous = getPreferences(0).getString("tree:" + tree, null);
        android.content.SharedPreferences.Editor edit = getPreferences(0).edit();
        if (path.startsWith("content://") && previous != null && new File(previous).isAbsolute()) {
            edit.putString("save-source:" + path, previous);
            paths.remove(previous);
        }
        paths.add(path);
        String label=importedFolderName(tree);
        edit.putStringSet("library",paths).putString("tree:"+tree,path)
            .putString("game",path).apply();
        if(!isAppOwnedPath(path) && !path.startsWith("content://")) syncLegacyPath(path,true);
        rememberLabel(path,label);
        game=path; importing=false;
        if(!isFinishing() && !isDestroyed()) library();
    }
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
