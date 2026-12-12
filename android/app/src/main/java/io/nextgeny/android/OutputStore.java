package io.nextgeny.android;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Environment;
import android.provider.DocumentsContract;
import android.provider.MediaStore;
import android.provider.OpenableColumns;

import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;

final class OutputStore {
    private OutputStore() {}

    static MediaEngine.Saved publish(Context context, Path file, String name, String mime, Uri folder,
            ProcessRunner.Job job) throws Exception {
        job.check();
        ContentResolver resolver = context.getContentResolver();
        Uri target;
        boolean scopedDownloads = folder == null;
        if (scopedDownloads) {
            ContentValues values = new ContentValues();
            values.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
            values.put(MediaStore.MediaColumns.MIME_TYPE, mime);
            values.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/nextgenY/");
            values.put(MediaStore.MediaColumns.IS_PENDING, 1);
            target = resolver.insert(MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), values);
        } else {
            String id = DocumentsContract.getTreeDocumentId(folder);
            Uri directory = DocumentsContract.buildDocumentUriUsingTree(folder, id);
            target = DocumentsContract.createDocument(resolver, directory, mime, name);
        }
        if (target == null) throw new MediaFailure("write");
        boolean completed = false;
        try {
            try (InputStream source = Files.newInputStream(file);
                    OutputStream destination = resolver.openOutputStream(target)) {
                if (destination == null) throw new MediaFailure("write");
                MediaEngine.copy(source, destination, job);
            }
            job.check();
            if (scopedDownloads) {
                ContentValues ready = new ContentValues();
                ready.put(MediaStore.MediaColumns.IS_PENDING, 0);
                if (resolver.update(target, ready, null, null) != 1) throw new MediaFailure("write");
            }
            completed = true;
            String actual = name;
            try (var cursor = resolver.query(target, new String[]{OpenableColumns.DISPLAY_NAME},
                    null, null, null)) {
                if (cursor != null && cursor.moveToFirst() && cursor.getString(0) != null) {
                    actual = cursor.getString(0);
                }
            } catch (RuntimeException ignored) {
                // The original requested name is enough to represent the result.
            }
            return new MediaEngine.Saved(target, actual, mime, Files.size(file));
        } finally {
            if (!completed) {
                try {
                    if (scopedDownloads) resolver.delete(target, null, null);
                    else DocumentsContract.deleteDocument(resolver, target);
                } catch (Exception ignored) {
                    // Only the new document created by this operation can be cleaned up.
                }
            }
        }
    }
}
