package com.github.hutler.localmediatv;

import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.*;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.webkit.WebView;
import android.widget.Toast;
import java.io.File;
import java.io.IOException;

// One instance per connected page. No web content can invoke the installer.
@SuppressWarnings("deprecation") // Android 7 uses the legacy signature and version APIs.
final class Updates {
    private static final int SETTINGS = 81, INSTALL = 82;
    private static final int FLAGS = Build.VERSION.SDK_INT >= 28
            ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES;
    private final TV tv;
    private final WebView page;
    private final String origin;
    private final PackageManager pm;
    private Thread worker;
    private AlertDialog dialog;
    private boolean closed, resumeInstall;

    Updates(TV tv, WebView page, String origin) {
        this.tv = tv;
        this.page = page;
        this.origin = origin;
        pm = tv.getPackageManager();
    }

    static long code(PackageInfo info) {
        return Build.VERSION.SDK_INT >= 28 ? info.getLongVersionCode() : info.versionCode;
    }

    private static Signature[] signers(PackageInfo info) {
        if (Build.VERSION.SDK_INT < 28) return info.signatures;
        return info.signingInfo == null ? null : info.signingInfo.getApkContentsSigners();
    }

    private boolean verified(File file, UpdateSource update) throws PackageManager.NameNotFoundException {
        PackageInfo local = pm.getPackageInfo(tv.getPackageName(), FLAGS);
        PackageInfo candidate = pm.getPackageArchiveInfo(file.getPath(), FLAGS);
        if (candidate == null || !local.packageName.equals(candidate.packageName)
                || code(candidate) != update.code || code(candidate) <= code(local)
                || !update.version.equals(candidate.versionName)) return false;
        Signature[] a = signers(local), b = signers(candidate);
        return a != null && b != null && a.length == 1 && b.length == 1 && a[0].equals(b[0]);
    }

    void resume() {
        if (!closed && resumeInstall) {
            resumeInstall = false;
            install(false);
        }
    }

    void request() {
        if (closed || worker != null || (dialog != null && dialog.isShowing())) return;
        worker = new Thread(() -> {
            Thread task = Thread.currentThread();
            try {
                long installed = code(pm.getPackageInfo(tv.getPackageName(), 0));
                UpdateSource update = UpdateSource.check(origin, installed);
                if (update != null) {
                    tv.runOnUiThread(() -> offer(task, update));
                    return;
                }
            } catch (Exception ignored) {}
            tv.runOnUiThread(() -> {
                if (worker != task) return;
                worker = null;
                message("Обновление недоступно. Обновите каталог и попробуйте снова.");
            });
        }, "TVVersion");
        worker.start();
    }

    private void offer(Thread task, UpdateSource update) {
        if (worker != task || closed) return;
        page.evaluateJavascript("!!document.getElementById('player') && document.getElementById('player').hidden", idle -> {
            if (worker != task || closed) return;
            worker = null;
            if (!"true".equals(idle) || !tv.hasWindowFocus() || tv.isFinishing()) return;
            dialog = new AlertDialog.Builder(tv)
                    .setTitle("Доступна новая версия Local Media TV")
                    .setMessage("Скачать версию " + update.version + " с домашнего сервера "
                            + origin.substring(7) + " и открыть установщик Android?")
                    .setNegativeButton("Позже", null)
                    .setPositiveButton("Обновить", (d, which) -> download(update))
                    .show();
            dialog.getButton(AlertDialog.BUTTON_NEGATIVE).requestFocus();
        });
    }

    private void download(UpdateSource update) {
        dialog = new AlertDialog.Builder(tv)
                .setTitle("Обновление Local Media TV")
                .setMessage("Скачиваем и проверяем APK…")
                .setNegativeButton("Отмена", (d, which) -> cancel())
                .setOnCancelListener(d -> cancel())
                .show();
        worker = new Thread(() -> {
            Thread task = Thread.currentThread();
            File file = null;
            try {
                file = File.createTempFile("update-", ".apk", tv.getCacheDir());
                update.download(file);
                if (!verified(file, update)) throw new IOException("Package mismatch");
                File checked = file;
                tv.runOnUiThread(() -> complete(task, checked));
            } catch (Exception e) {
                if (file != null) file.delete();
                tv.runOnUiThread(() -> complete(task, null));
            }
        }, "TVUpdate");
        worker.start();
    }

    private void complete(Thread task, File file) {
        if (closed || worker != task) {
            if (file != null) file.delete();
            return;
        }
        worker = null;
        dialog.dismiss();
        if (file == null || !file.renameTo(UpdateProvider.apk(tv))) {
            if (file != null) file.delete();
            message("Не удалось скачать или проверить обновление. Текущая версия сохранена.");
            return;
        }
        install(true);
    }

    private void install(boolean allowSettings) {
        try {
            if (Build.VERSION.SDK_INT >= 26 && !pm.canRequestPackageInstalls()) {
                if (allowSettings) {
                    message("Разрешите установку для Local Media TV и вернитесь назад.");
                    tv.startActivityForResult(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:" + tv.getPackageName())), SETTINGS);
                } else {
                    UpdateProvider.apk(tv).delete();
                    message("Установка не разрешена. Обновление отложено.");
                }
                return;
            }
            Intent install = new Intent(Intent.ACTION_INSTALL_PACKAGE, UpdateProvider.URI)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    .putExtra(Intent.EXTRA_RETURN_RESULT, true);
            tv.startActivityForResult(install, INSTALL);
        } catch (RuntimeException e) {
            UpdateProvider.apk(tv).delete();
            message("Установщик недоступен. Скачайте APK со страницы медиасервера.");
        }
    }

    void result(int request) {
        if (request == SETTINGS) resumeInstall = true;
        if (request == INSTALL) {
            tv.revokeUriPermission(UpdateProvider.URI, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            UpdateProvider.apk(tv).delete();
        }
    }

    private void message(String text) {
        Toast.makeText(tv, text, Toast.LENGTH_LONG).show();
    }

    private void cancel() {
        if (worker != null) worker.interrupt();
        worker = null;
    }

    void pause() {
        if (worker != null) {
            cancel();
            if (dialog != null) dialog.dismiss();
        }
    }

    void close() {
        closed = true;
        cancel();
        if (dialog != null) dialog.dismiss();
    }
}
