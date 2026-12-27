package com.github.hutler.localmediatv;

import android.app.Activity;
import android.content.SharedPreferences;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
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

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getPreferences(MODE_PRIVATE);
        address = prefs.getString("address", "");
        if (Address.origin(address) == null) form("");
        else connect(Address.origin(address));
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
        Button button = new Button(this);
        button.setText("Подключиться");
        button.setAllCaps(false);
        button.setTextSize(18);
        button.setTextColor(MINT);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(dp(370), dp(56));
        params.topMargin = dp(15);
        layout.addView(button, params);
        for (View v : new View[]{field, button}) {
            style(v, false);
            v.setOnFocusChangeListener(this::style);
        }
        button.setOnClickListener(v -> {
            address = field.getText().toString().trim();
            String server = Address.origin(address);
            if (server == null) {
                hint.setTextColor(0xffffb38c);
                hint.setText("Укажите локальный IPv4 и порт, например 192.168.1.10:8080");
                field.requestFocus();
            } else connect(server);
        });
        field.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_GO && action != EditorInfo.IME_ACTION_DONE) return false;
            return button.performClick();
        });
        setContentView(layout);
        releaseBrowser();
        if (address.isEmpty()) field.requestFocus();
        else button.requestFocus();
    }

    private void connect(String server) {
        ready = false;
        final WebView page = new WebView(this);
        browser = page;
        page.setBackgroundColor(DARK);
        WebSettings settings = page.getSettings();
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setJavaScriptEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setUserAgentString(settings.getUserAgentString() + " LocalMediaTV/1");
        page.setWebChromeClient(new WebChromeClient());
        final String home = server + "/";
        page.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest r) {
                String url = r.getUrl().toString();
                return !url.equals(home) && !url.startsWith(home + "#");
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest r) {
                if (r.getUrl().toString().startsWith(home)) return null;
                return new WebResourceResponse("text/plain", "UTF-8", new ByteArrayInputStream(new byte[0]));
            }
            @Override public void onReceivedError(WebView w, WebResourceRequest r, WebResourceError error) {
                if (r.isForMainFrame()) offline(page);
            }
            @Override public void onPageFinished(WebView w, String url) {
                if (browser != page || ready) return;
                page.evaluateJavascript("typeof window.mediaRemote === 'function'", ok -> {
                    if (browser != page) return;
                    if (!"true".equals(ok)) {
                        offline(page);
                        return;
                    }
                    ready = true;
                    page.setVisibility(View.VISIBLE);
                    page.requestFocus();
                    prefs.edit().putString("address", address).apply();
                    getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                });
            }
        });
        FrameLayout screen = new FrameLayout(this);
        screen.setBackgroundColor(DARK);
        TextView message = new TextView(this);
        message.setText("Подключаемся к " + server + "…");
        message.setTextColor(MINT);
        message.setGravity(Gravity.CENTER);
        message.setTextSize(20);
        screen.addView(message);
        page.setVisibility(View.INVISIBLE);
        screen.addView(page);
        setContentView(screen);
        page.loadUrl(home);
        page.postDelayed(() -> { if (!ready) offline(page); }, 12000);
    }

    private void offline(WebView page) {
        page.post(() -> {
            if (browser == page && !ready) form("Нет связи. Проверьте адрес, сеть и версию сервера.");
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
            case KeyEvent.KEYCODE_MEDIA_FAST_FORWARD: return "MediaFastForward";
            case KeyEvent.KEYCODE_MEDIA_REWIND: return "MediaRewind";
            default: return null;
        }
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        String key = keyName(event.getKeyCode());
        WebView page = browser;
        if (page == null || key == null) return super.dispatchKeyEvent(event);
        if (event.getAction() != KeyEvent.ACTION_DOWN) return true;
        if (event.getRepeatCount() > 0 && !key.startsWith("Arrow")) return true;
        if (!ready) {
            if (key.equals("Back")) form("");
            return true;
        }
        // Only fixed key names cross the boundary. No native JS interface.
        page.evaluateJavascript("window.mediaRemote('" + key + "')", handled -> {
            if (browser == page && key.equals("Back") && !"true".equals(handled)) form("");
        });
        return true;
    }

    @Override protected void onPause() {
        if (browser != null) {
            browser.evaluateJavascript("var movie=document.querySelector('video');if(movie)movie.pause()", null);
            browser.onPause();
        }
        super.onPause();
    }

    @Override protected void onResume() {
        super.onResume();
        if (browser != null) browser.onResume();
    }

    private void releaseBrowser() {
        WebView old = browser;
        browser = null;
        ready = false;
        if (old != null) {
            old.stopLoading();
            if (old.getParent() instanceof FrameLayout) ((FrameLayout) old.getParent()).removeView(old);
            old.destroy();
        }
    }

    @Override protected void onDestroy() {
        if (browser != null) setContentView(new View(this));
        releaseBrowser();
        super.onDestroy();
    }
}
