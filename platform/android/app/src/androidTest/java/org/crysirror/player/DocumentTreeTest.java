// SPDX-License-Identifier: MPL-2.0
package org.crysirror.player;

import android.content.*;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import java.io.File;
import java.io.FileNotFoundException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import org.json.JSONObject;

/** Real JNI and seekable descriptors with an in-process document provider.
 * Neither the picker nor access to any user directory is needed. */
final class DocumentTreeTest extends ContentProvider {
    private final String root = "selected:folder";
    private final Uri tree = DocumentsContract.buildTreeDocumentUri("test.provider", root);
    private File pack;
    private int opens;
    @Override public boolean onCreate() { return true; }
    @Override public String getType(Uri u) { return "application/octet-stream"; }
    @Override public Uri insert(Uri u, ContentValues v) { throw new AssertionError(); }
    @Override public int delete(Uri u, String s, String[] a) { throw new AssertionError(); }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { throw new AssertionError(); }
    @Override public Cursor query(Uri u, String[] columns, String s, String[] args, String sort) {
        MatrixCursor rows = new MatrixCursor(columns);
        String id = DocumentsContract.getDocumentId(u);
        if (root.equals(id)) {
            rows.addRow(new Object[]{"GameData", "directory/7", Document.MIME_TYPE_DIR, null});
        } else if ("directory/7".equals(id)) {
            rows.addRow(new Object[]{"data1.pack", "opaque/11", getType(u), pack.length()});
        } else throw new AssertionError("Unexpected directory");
        return rows;
    }
    @Override public ParcelFileDescriptor openFile(Uri u, String mode) throws FileNotFoundException {
        if (!"opaque/11".equals(DocumentsContract.getDocumentId(u)) || !"r".equals(mode))
            throw new AssertionError("Invalid document or mode");
        opens++;
        return ParcelFileDescriptor.open(pack, ParcelFileDescriptor.MODE_READ_ONLY);
    }
    private static void entry(ByteBuffer bytes, String path, int offset, int length) {
        byte[] name = path.getBytes(StandardCharsets.US_ASCII);
        bytes.putShort((short)name.length);
        int seed = (0xc4 ^ 0x3e) + name.length;
        for (int i = 1; i <= name.length; i++)
            bytes.put((byte)(name[i-1] ^ ((i ^ seed) + i)));
        bytes.putLong(offset).putInt(length).putInt(length).putInt(0).putInt(0).putInt(0);
    }
    String run(Context context) throws Exception {
        pack = new File(context.getCacheDir(), "qa.pack");
        ByteBuffer bytes = ByteBuffer.allocate(512).order(ByteOrder.LITTLE_ENDIAN);
        byte[] script = "@@top\n\t\\wait,10000\n".getBytes(StandardCharsets.US_ASCII);
        byte[] settings = "ScreenWidth=640\r\nScreenHeight=480\r\n".getBytes(StandardCharsets.US_ASCII);
        bytes.put(script).put(settings);
        int index = bytes.position();
        entry(bytes, "startup.s", 0, script.length);
        entry(bytes, "system/etc/game.txt", script.length, settings.length);
        bytes.put("FilePackVer1.0\0\0".getBytes(StandardCharsets.US_ASCII)).putInt(2).putLong(index);
        Files.write(pack.toPath(), Arrays.copyOf(bytes.array(), bytes.position()));
        attachInfo(context, null);
        ContentResolver resolver = ContentResolver.wrap(this);
        java.util.concurrent.atomic.AtomicReference<Intent> opened = new java.util.concurrent.atomic.AtomicReference<>();
        Context scoped = new ContextWrapper(context) {
            @Override public ContentResolver getContentResolver() { return resolver; }
            @Override public void startActivity(Intent i) {
                if (!opened.compareAndSet(null, i)) throw new AssertionError("Duplicate launch");
            }
        };
        DocumentTree docs = new DocumentTree(scoped, tree.toString());
        if (docs.size("GameData/../data1.pack") != -1 || docs.size("GameData/data1.pack") != pack.length()
            || docs.size("/GameData") != -1 || docs.size("GameData") != -2)
            throw new AssertionError("Tree scope or length");
        for (String invalid : new String[]{"intent://foo", "file:///a", "https://name@host/"}) {
            try {
                docs.openUrl(invalid);
                throw new AssertionError("Unsafe URL");
            } catch (IllegalArgumentException expected) { }
        }
        String link = "https://example.invalid/path?q=1";
        docs.openUrl(link);
        Intent intent = opened.get();
        if (intent == null || !Intent.ACTION_VIEW.equals(intent.getAction())
            || !intent.hasCategory(Intent.CATEGORY_BROWSABLE) || !link.equals(intent.getDataString())
            || (intent.getFlags() & Intent.FLAG_ACTIVITY_NEW_TASK) == 0)
            throw new AssertionError("Web link dispatch");
        Native.initialize(scoped);
        JSONObject result = new JSONObject(Native.probe(tree.toString()));
        if (!"QLIE".equals(result.optString("engine")) || opens != 1)
            throw new AssertionError("SAF QLIE probe " + result + ", opens " + opens);
        return tree.toString();
    }
}
