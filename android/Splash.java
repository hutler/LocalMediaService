package com.github.hutler.localmediatv;

import android.content.Context;
import android.graphics.BitmapFactory;
import android.graphics.Typeface;
import android.graphics.drawable.BitmapDrawable;
import android.media.AudioAttributes;
import android.media.SoundPool;
import android.os.SystemClock;
import android.text.SpannableString;
import android.text.style.ForegroundColorSpan;
import android.view.Gravity;
import android.view.View.MeasureSpec;
import android.widget.*;

// Keep discovery and the WebView running behind one opaque layer. Fading its
// opacity blends the logo directly into the live screen, without a black frame.
final class Splash {
    private final FrameLayout root;
    private final LinearLayout cover;
    private final Runnable done;
    private final long start = SystemClock.uptimeMillis();
    private final Runnable fade = this::fadeOut;
    private boolean fading, removed;
    private SoundPool sound;

    Splash(FrameLayout root, Runnable done) {
        this.root = root;
        this.done = done;
        Context context = root.getContext();
        float dp = context.getResources().getDisplayMetrics().density;
        cover = new LinearLayout(context);
        cover.setBackgroundColor(0xff0b1017);
        cover.setOrientation(LinearLayout.VERTICAL);
        cover.setGravity(Gravity.CENTER);
        TextView title = new TextView(context);
        title.setTextSize(29);
        title.setGravity(Gravity.CENTER);
        title.setTextColor(0xffffefcf);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setPadding(0, Math.round(12 * dp), 0, 0);
        SpannableString name = new SpannableString("Local Media TV");
        name.setSpan(new ForegroundColorSpan(0xff69efc5), name.length() - 2, name.length(), 0);
        title.setText(name);
        // Reserve the actual caption height before fitting the logo on short screens.
        int width = context.getResources().getDisplayMetrics().widthPixels;
        int height = context.getResources().getDisplayMetrics().heightPixels;
        title.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED));
        int available = Math.min(width, height - title.getMeasuredHeight()) - Math.round(24 * dp);
        int size = Math.min(Math.round(354 * dp), Math.max(1, available));
        ImageView mascot = new ImageView(context);
        // Decode the original pixels instead of enlarging a density-scaled launcher icon.
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inScaled = false;
        BitmapDrawable logo = new BitmapDrawable(context.getResources(),
                BitmapFactory.decodeResource(context.getResources(), R.drawable.mascot, options));
        logo.setFilterBitmap(false);
        mascot.setImageDrawable(logo);
        cover.addView(mascot, size, size);
        cover.addView(title, LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        root.addView(cover);
        cover.postDelayed(fade, 2300);
        try {
            sound = new SoundPool.Builder().setMaxStreams(1).setAudioAttributes(
                    new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()).build();
            sound.setOnLoadCompleteListener((pool, id, status) -> {
                if (status == 0 && !removed && !fading && SystemClock.uptimeMillis() - start < 600)
                    pool.play(id, .55f, .55f, 1, 0, 1f);
            });
            sound.load(context, R.raw.hello, 1);
        } catch (RuntimeException ignored) {
            // A TV without audio output should still open the library.
        }
    }

    void finish() {
        if (removed || fading) return;
        cover.removeCallbacks(fade);
        cover.postDelayed(fade, Math.max(0, start + 1050 - SystemClock.uptimeMillis()));
    }

    private void fadeOut() {
        if (removed || fading) return;
        fading = true;
        cover.animate().alpha(0f).setDuration(380).withEndAction(this::skip).start();
    }

    void skip() {
        if (removed) return;
        removed = true;
        cover.removeCallbacks(fade);
        cover.animate().cancel();
        if (sound != null) sound.release();
        root.removeView(cover);
        done.run();
    }
}
