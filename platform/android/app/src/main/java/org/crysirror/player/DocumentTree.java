// SPDX-License-Identifier: MPL-2.0
package org.crysirror.player;

import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.system.Os;
import android.system.OsConstants;
import java.io.IOException;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.TreeMap;
import org.json.JSONArray;

/** JNI capability created for one session, never constructed from script paths. */
final class DocumentTree {
    private static final class Entry {
        final String id;
        final boolean directory;
        final long size;
        Entry(String id, boolean directory, long size) {
            this.id = id;
            this.directory = directory;
            this.size = size;
        }
    }
    private final Context context;
    private final Uri tree;
    private final LinkedHashMap<String,Map<String,Entry>> cache = new LinkedHashMap<>(16, .75f, true);
    private int entries;
    DocumentTree(Context context, String uri) {
        this.context = context;
        tree = uri.isEmpty() ? null : Uri.parse(uri);
        if (tree != null && (!"content".equals(tree.getScheme()) || !DocumentsContract.isTreeUri(tree)))
            throw new IllegalArgumentException("Expected a document tree");
    }

    private static boolean valid(String name) {
        return name != null && !name.isEmpty() && !name.equals(".") && !name.equals("..")
            && name.indexOf('/') < 0 && name.indexOf('\\') < 0 && name.indexOf(0) < 0;
    }

    // IDs are opaque. Only descend through actual children reported by the provider.
    private synchronized Map<String,Entry> children(String id) throws IOException {
        Map<String,Entry> found = cache.get(id);
        if (found != null) return found;
        Map<String,Entry> result = new TreeMap<>();
        Uri uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id);
        String[] columns = { Document.COLUMN_DISPLAY_NAME, Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE };
        try (Cursor c = context.getContentResolver().query(uri, columns, null, null, null)) {
            if (c == null || c.getExtras().getBoolean(DocumentsContract.EXTRA_LOADING))
                throw new IOException("Directory not available");
            while (c.moveToNext()) {
                String name = c.getString(0);
                if (!valid(name) || c.isNull(1) || result.containsKey(name))
                    throw new IOException("Invalid or ambiguous document name");
                if (result.size() >= 65536) throw new IOException("Directory entry limit");
                result.put(name, new Entry(c.getString(1), Document.MIME_TYPE_DIR.equals(c.getString(2)),
                    c.isNull(3) ? -1 : c.getLong(3)));
            }
        }
        while (cache.size() >= 64 || entries + result.size() > 65536)
            entries -= cache.remove(cache.keySet().iterator().next()).size();
        cache.put(id, result);
        entries += result.size();
        return result;
    }

    private Entry resolve(String path) throws IOException {
        Entry current = new Entry(DocumentsContract.getTreeDocumentId(tree), true, 0);
        if (path.isEmpty()) return current;
        for (String name : path.split("/", -1)) {
            if (!valid(name) || !current.directory) return null;
            current = children(current.id).get(name);
            if (current == null) return null;
        }
        return current;
    }

    String names(String path) throws IOException {
        Entry e = resolve(path);
        if (e == null || !e.directory) return null;
        return new JSONArray(children(e.id).keySet()).toString();
    }

    private ParcelFileDescriptor open(Entry e) throws IOException {
        Uri uri = DocumentsContract.buildDocumentUriUsingTree(tree, e.id);
        ParcelFileDescriptor file = context.getContentResolver().openFileDescriptor(uri, "r");
        if (file == null) throw new IOException("Cannot open document");
        return file;
    }

    long size(String path) throws IOException {
        Entry e = resolve(path);
        if (e == null) return -1;
        if (e.directory) return -2;
        if (e.size >= 0) return e.size;
        try (ParcelFileDescriptor file = open(e)) {
            long n = file.getStatSize();
            if (n < 0) throw new IOException("Unknown document size");
            return n;
        }
    }

    int openFd(String path) throws Exception {
        Entry e = resolve(path);
        if (e == null || e.directory) return -1;
        try (ParcelFileDescriptor file = open(e)) {
            Os.lseek(file.getFileDescriptor(), 0, OsConstants.SEEK_CUR);
            return file.detachFd();
        }
    }

    void openUrl(String url) {
        Uri uri = Uri.parse(url).normalizeScheme();
        if (!("https".equals(uri.getScheme()) || "http".equals(uri.getScheme()))
            || uri.getHost() == null || uri.getHost().isEmpty() || uri.getUserInfo() != null
            || url.indexOf('\\') >= 0) throw new IllegalArgumentException("Invalid web link");
        context.startActivity(new Intent(Intent.ACTION_VIEW, uri)
            .addCategory(Intent.CATEGORY_BROWSABLE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }
}
