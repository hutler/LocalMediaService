package com.github.hutler.localmediatv;

import android.app.Activity;
import android.content.SharedPreferences;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.os.SystemClock;
import android.text.InputType;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.webkit.*;
import android.widget.*;
import java.io.ByteArrayInputStream;

public final class TV extends Activity {
    private static final int MINT = 0xff69efc5, DARK = 0xff0b1017;
    private SharedPreferences prefs;
    private String address;
    private WebView browser;
    private boolean ready;
    private Thread search;
    private long lastWake = -5000;
    private FrameLayout root;
    private Splash splash;
    private Updates updates;
    private NativePlayer playback;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getPreferences(MODE_PRIVATE);
        address = prefs.getString("address", "");
        root = new FrameLayout(this);
        root.setBackgroundColor(DARK);
        setContentView(root);
        discover(true, "");
        if (state == null) {
            splash = new Splash(root, () -> splash = null);
        }
    }

    private void present(View screen) {
        if (root.getChildCount() != 0) root.removeViewAt(0);
        root.addView(screen, 0);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private void style(View view, boolean focused) {
        GradientDrawable box = new GradientDrawable();
        box.setCornerRadius(dp(10));
        box.setColor(focused ? 0xff193940 : 0xff1c2732);
        box.setStroke(dp(2), focused ? MINT : Color.TRANSPARENT);
        view.setBackground(box);
        view.setPadding(dp(16), dp(12), dp(16), dp(12));
    }

    private Button option(LinearLayout list, String title, Runnable action) {
        Button button = new Button(this);
        button.setText(title);
        button.setAllCaps(false);
        button.setTextSize(18);
        button.setTextColor(MINT);
        style(button, false);
        button.setOnFocusChangeListener(this::style);
        button.setOnClickListener(v -> action.run());
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(dp(380), dp(54));
        params.topMargin = dp(10);
        list.addView(button, params);
        return button;
    }

    private void discover(boolean auto, String error) {
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (search != null) search.interrupt();
        ScrollView screen = new ScrollView(this);
        screen.setFillViewport(true);
        screen.setBackgroundColor(DARK);
        LinearLayout list = new LinearLayout(this);
        list.setPadding(0, dp(28), 0, dp(28));
        list.setOrientation(LinearLayout.VERTICAL);
        list.setGravity(Gravity.CENTER);
        screen.addView(list);
        TextView hint = new TextView(this);
        hint.setText("Ищем медиасервер в домашней сети…");
        hint.setTextSize(20);
        hint.setTextColor(Color.WHITE);
        hint.setPadding(0, 0, 0, dp(12));
        list.addView(hint);
        present(screen);
        releaseBrowser();
        search = new Thread(() -> {
            Thread worker = Thread.currentThread();
            java.util.List<String> servers = Discovery.find();
            runOnUiThread(() -> {
                if (worker != search || isFinishing() || isDestroyed()) return;
                search = null;
                String saved = Address.origin(address);
                String known = auto ? Discovery.automatic(servers, saved) : null;
                if (known != null) {
                    connect(known);
                    return;
                }
                boolean empty = servers.isEmpty();
                hint.setText(!error.isEmpty() ? error : empty
                        ? "Сервер не найден. Проверьте подключение и запуск на ПК."
                        : "Сверьте адрес с окном на ПК и выберите медиасервер");
                if (saved != null && !servers.contains(saved)) servers.add(0, saved);
                for (String server : servers) {
                    String label = server.substring(7) + (server.equals(saved) ? "   ·   Последний" : "");
                    option(list, label, () -> connect(server));
                }
                option(list, "Искать снова", () -> discover(true, ""));
                option(list, "Ввести адрес вручную", () -> form(""));
                list.getChildAt(1).requestFocus();
                if (splash != null) splash.finish();
            });
        }, "LocalMediaDiscovery");
        search.start();
    }

    private void form(String error) {
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setGravity(Gravity.CENTER);
        layout.setBackgroundColor(DARK);
        TextView title = new TextView(this);
        title.setText("Медиатека");
        title.setTextSize(32);
        title.setTextColor(Color.WHITE);
        layout.addView(title);
        TextView hint = new TextView(this);
        hint.setText(error.isEmpty() ? "Введите адрес сервера с компьютера" : error);
        hint.setTextSize(17);
        hint.setTextColor(error.isEmpty() ? 0xffafbfcd : 0xffffb38c);
        hint.setPadding(0, dp(10), 0, dp(20));
        layout.addView(hint);
        EditText field = new EditText(this);
        field.setSingleLine(true);
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        field.setImeOptions(EditorInfo.IME_ACTION_GO);
        field.setHint("192.168.1.10:8080");
        field.setText(address);
        field.setSelectAllOnFocus(true);
        layout.addView(field, dp(370), dp(56));
        style(field, false);
        field.setOnFocusChangeListener(this::style);
        Button button = option(layout, "Подключиться", () -> {
            String server = Address.origin(field.getText().toString());
            if (server == null) {
                hint.setTextColor(0xffffb38c);
                hint.setText("Укажите локальный IPv4 и порт, например 192.168.1.10:8080");
                field.requestFocus();
            } else connect(server);
        });
        option(layout, "К поиску серверов", () -> discover(false, ""));
        field.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_GO && action != EditorInfo.IME_ACTION_DONE) return false;
            return button.performClick();
        });
        present(layout);
        releaseBrowser();
        if (address.isEmpty()) field.requestFocus();
        else button.requestFocus();
    }

    private void connect(String server) {
        ready = false;
        String saved = server.equals(Address.origin(address)) ? prefs.getString("mac", "") : "";
        final String[] detected = {""};
        final WebView page = new WebView(this);
        browser = page;
        FrameLayout screen = new FrameLayout(this);
        TextView message = new TextView(this);
        page.setBackgroundColor(Color.TRANSPARENT);
        WebSettings settings = page.getSettings();
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        try {
            long code = Updates.code(getPackageManager().getPackageInfo(getPackageName(), 0));
            settings.setUserAgentString(settings.getUserAgentString() + " LocalMediaTV/" + code + " LMSExo/1");
        } catch (android.content.pm.PackageManager.NameNotFoundException impossible) {
            throw new IllegalStateException(impossible);
        }
        page.setWebChromeClient(new WebChromeClient());
        final String home = server + "/";
        page.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest r) {
                String url = r.getUrl().toString();
                if (url.equals(home + "update-tv") && r.isForMainFrame() && !r.isRedirect()
                        && browser == page && ready && updates != null && hasWindowFocus()) {
                    updates.request();
                    return true;
                }
                return !url.equals(home) && !url.startsWith(home + "#");
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest r) {
                if (r.getUrl().toString().startsWith(home)) return null;
                return new WebResourceResponse("text/plain", "UTF-8", new ByteArrayInputStream(new byte[0]));
            }
            @Override public void onReceivedError(WebView w, WebResourceRequest r, WebResourceError error) {
                if (r.isForMainFrame()) offline(page);
            }
            @Override public void onPageStarted(WebView w, String url, android.graphics.Bitmap icon) {
                if (browser == page && ready) disconnect();
            }
            @Override public void onPageFinished(WebView w, String url) {
                if (browser != page || ready) return;
                if (!url.equals(home) && !url.startsWith(home + "#")) { offline(page); return; }
                page.evaluateJavascript("typeof window.mediaRemote === 'function'", ok -> {
                    if (browser != page || ready) return;
                    if (!"true".equals(ok)) {
                        offline(page);
                        return;
                    }
                    ready = true;
                    message.setVisibility(View.GONE);
                    playback = new NativePlayer(TV.this, page, screen, server, () -> {
                        if (ready && resumed && browser == page) wake(detected[0]);
                    });
                    playback.background(!resumed);
                    page.setVisibility(View.VISIBLE);
                    page.requestFocus();
                    address = server.substring(7);
                    if (!address.contains(":")) address += ":80";
                    prefs.edit().putString("address", address).putString("mac", detected[0]).apply();
                    getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                    updates = new Updates(TV.this, page, server);
                    if (splash != null) splash.finish();
                });
            }
        });
        screen.setBackgroundColor(Color.BLACK);
        message.setText("Подключаемся к " + server + "…");
        message.setTextColor(MINT);
        message.setGravity(Gravity.CENTER);
        message.setTextSize(20);
        screen.addView(message);
        page.setVisibility(View.INVISIBLE);
        screen.addView(page);
        present(screen);
        search = new Thread(() -> {
            Thread worker = Thread.currentThread();
            boolean known = Wake.packet(saved) != null;
            long deadline = SystemClock.elapsedRealtime() + (known ? 45000 : 10000);
            while (!worker.isInterrupted()) {
                try {
                    String mac = Wake.probe(server);
                    runOnUiThread(() -> {
                        if (search != worker || browser != page) return;
                        search = null;
                        detected[0] = mac;
                        page.loadUrl(home);
                        page.postDelayed(() -> { if (!ready) offline(page); }, 12000);
                    });
                    return;
                } catch (java.io.IOException | SecurityException unavailable) {
                    if (SystemClock.elapsedRealtime() >= deadline) break;
                    runOnUiThread(() -> {
                        if (search != worker || browser != page || !resumed) return;
                        if (splash != null) splash.finish();
                        message.setText((known ? "Пробуждаем ПК…" : "Повторяем подключение…")
                                + "\nНазад — отменить");
                        if (known) wake(saved);
                    });
                    try { Thread.sleep(2000); }
                    catch (InterruptedException cancelled) { return; }
                }
            }
            offline(page);
        }, "LMS-connect");
        search.start();
    }

    private void wake(String mac) {
        long now = SystemClock.elapsedRealtime();
        if (now - lastWake < 5000 || mac.isEmpty()) return;
        lastWake = now;
        new Thread(() -> Wake.send(mac), "LMS-wake").start();
    }

    private void offline(WebView page) {
        page.post(() -> {
            if (browser == page && !ready) discover(false, "Нет связи. Выберите сервер или проверьте адрес.");
        });
    }

    private static String keyName(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_DPAD_CENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
            case KeyEvent.KEYCODE_ENTER: return "Enter";
            case KeyEvent.KEYCODE_DPAD_LEFT: return "ArrowLeft";
            case KeyEvent.KEYCODE_DPAD_RIGHT: return "ArrowRight";
            case KeyEvent.KEYCODE_DPAD_UP: return "ArrowUp";
            case KeyEvent.KEYCODE_DPAD_DOWN: return "ArrowDown";
            case KeyEvent.KEYCODE_BACK: return "Back";
            case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE: return "MediaPlayPause";
            case KeyEvent.KEYCODE_MEDIA_PAUSE: return "MediaPause";
            case KeyEvent.KEYCODE_MEDIA_PLAY: return "MediaPlay";
            case KeyEvent.KEYCODE_MEDIA_STOP: return "MediaStop";
            case KeyEvent.KEYCODE_MEDIA_NEXT: return "MediaTrackNext";
            case KeyEvent.KEYCODE_MEDIA_PREVIOUS: return "MediaTrackPrevious";
            case KeyEvent.KEYCODE_MEDIA_FAST_FORWARD: return "MediaFastForward";
            case KeyEvent.KEYCODE_MEDIA_REWIND: return "MediaRewind";
            default: return null;
        }
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        String key = keyName(event.getKeyCode());
        if (splash != null && key != null) {
            if (event.getAction() == KeyEvent.ACTION_DOWN) splash.skip();
            return true;
        }
        WebView page = browser;
        if (page == null || key == null) return super.dispatchKeyEvent(event);
        if (event.getAction() != KeyEvent.ACTION_DOWN) return true;
        if (event.getRepeatCount() > 0 && !key.startsWith("Arrow")) return true;
        if (!ready) {
            if (key.equals("Back")) discover(false, "");
            return true;
        }
        // Only fixed key names cross the boundary. No native JS interface.
        page.evaluateJavascript("window.mediaRemote('" + key + "')", handled -> {
            if (browser == page && key.equals("Back") && !"true".equals(handled)) discover(false, "");
        });
        return true;
    }

    private boolean resumed;
    @Override protected void onPause() {
        resumed = false;
        if (playback != null) playback.background(true);
        if (splash != null) splash.skip();
        if (updates != null) updates.pause();
        if (browser != null) {
            browser.evaluateJavascript("if(window.mediaActivity)mediaActivity.visible(false);if(window.savePlayback)savePlayback();var movie=document.querySelector('video');if(movie)movie.pause()", null);
            browser.onPause();
        }
        super.onPause();
    }

    @Override protected void onStop() {
        if (playback != null) playback.suspend();
        super.onStop();
    }

    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        if (playback != null) playback.background(false);
        if (browser != null) {
            browser.onResume();
            if (ready) browser.evaluateJavascript("if(window.mediaActivity)mediaActivity.visible(true)", null);
        }
        if (updates != null) updates.resume();
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (updates != null) updates.result(request);
    }

    private void disconnect() {
        ready = false;
        if (playback != null) playback.close();
        playback = null;
        if (updates != null) updates.close();
        updates = null;
    }

    private void releaseBrowser() {
        disconnect();
        WebView old = browser;
        browser = null;
        if (old != null) {
            old.stopLoading();
            if (old.getParent() instanceof FrameLayout) ((FrameLayout) old.getParent()).removeView(old);
            old.destroy();
        }
    }

    @Override protected void onDestroy() {
        if (search != null) search.interrupt();
        search = null;
        if (splash != null) splash.skip();
        releaseBrowser();
        super.onDestroy();
    }
}
