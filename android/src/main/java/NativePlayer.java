package com.github.hutler.localmediatv;

import android.app.Activity;
import android.media.MediaCodecInfo;
import android.media.MediaCodecInfo.CodecProfileLevel;
import android.media.MediaCodecList;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.view.*;
import android.webkit.*;
import android.widget.FrameLayout;
import androidx.media3.common.*;
import androidx.media3.exoplayer.*;
import androidx.media3.exoplayer.source.ProgressiveMediaSource;
import androidx.media3.exoplayer.upstream.DefaultAllocator;
import org.json.JSONException;
import org.json.JSONObject;

// The web catalog owns the controls and playlist. Only this activity owns the decoder.
final class NativePlayer extends WebMessagePort.WebMessageCallback implements Player.Listener {
    private final String origin;
    private final WebMessagePort channel;
    private final FrameLayout frame;
    private final SurfaceView surface;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private ExoPlayer player;
    private Buffer buffer;
    private int id;
    private boolean background;
    private float aspect;

    private final Runnable wake;

    NativePlayer(Activity activity, WebView page, FrameLayout frame, String origin, Runnable wake) {
        this.wake = wake;
        this.origin = origin;
        this.frame = frame;
        surface = new SurfaceView(activity);
        surface.setVisibility(View.GONE);
        frame.addView(surface, 0);
        shade = new View(activity);
        shade.setBackgroundColor(android.graphics.Color.BLACK);
        shade.setVisibility(View.GONE);
        frame.addView(shade, 1);
        lowMemory = activity.getSystemService(android.app.ActivityManager.class).isLowRamDevice();
        frame.addOnLayoutChangeListener(layout);
        WebMessagePort[] ports = page.createWebMessageChannel();
        channel = ports[0];
        channel.setWebMessageCallback(this);
        page.postWebMessage(new WebMessage("LMSExo/1" + capabilities(activity),
            new WebMessagePort[]{ports[1]}), Uri.parse(origin));
    }

    private static String capabilities(Activity activity) {
        StringBuilder caps = new StringBuilder();
        try {
            Display display = activity.getWindowManager().getDefaultDisplay();
            for (int type : display.getHdrCapabilities().getSupportedHdrTypes()) {
                if (type == Display.HdrCapabilities.HDR_TYPE_HDR10) caps.append(" PQ");
                if (type == Display.HdrCapabilities.HDR_TYPE_HLG) caps.append(" HLG");
            }
            for (MediaCodecInfo codec : new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos()) {
                if (codec.isEncoder()) continue;
                for (String mime : codec.getSupportedTypes()) {
                    if (!mime.equals("video/hevc") && !mime.equals("video/av01")
                            && !mime.equals("video/x-vnd.on2.vp9")) continue;
                    for (CodecProfileLevel p : codec.getCapabilitiesForType(mime).profileLevels) {
                        if (mime.equals("video/hevc") && (p.profile == CodecProfileLevel.HEVCProfileMain10
                                || p.profile == CodecProfileLevel.HEVCProfileMain10HDR10)) caps.append(" hevc");
                        if (mime.equals("video/av01") && (p.profile == CodecProfileLevel.AV1ProfileMain10
                                || p.profile == CodecProfileLevel.AV1ProfileMain10HDR10)) caps.append(" av1");
                        if (mime.endsWith("vp9") && (p.profile == CodecProfileLevel.VP9Profile2
                                || p.profile == CodecProfileLevel.VP9Profile2HDR)) caps.append(" vp9");
                    }
                }
            }
        } catch (RuntimeException ignored) { /* Broken vendor capability reports default to SDR. */ }
        return caps.toString();
    }

    private static final class Buffer extends DefaultLoadControl {
        volatile int seconds;
        Buffer(int target) {
            super(new DefaultAllocator(true, C.DEFAULT_BUFFER_SEGMENT_SIZE),
                60000, 60000, 1000, 2000, 48 * 1024 * 1024, false, 0, false);
            set(target);
        }
        void set(int target) { seconds = Math.max(5, Math.min(60, target)); }
        @Override public boolean shouldContinueLoading(LoadControl.Parameters p) {
            return p.bufferedDurationUs < seconds * 1000000L && super.shouldContinueLoading(p);
        }
    }

    @Override public void onMessage(WebMessagePort port, WebMessage message) {
        String data = message.getData();
        if (data == null || data.length() > 32768) return;
        try {
            JSONObject cmd = new JSONObject(data);
            int next = cmd.getInt("id");
            String action = cmd.getString("action");
            if (action.equals("wake")) {
                if (!background) wake.run();
                return;
            }
            if (action.equals("open")) {
                id = next;
                if (tail != null && incoming == null) {
                    incoming = cmd;
                    if (!single) {
                        tail.setAudioAttributes(AudioAttributes.DEFAULT, false);
                        open(cmd, true);
                    }
                } else {
                    release();
                    open(cmd, false);
                }
            } else if (next == id && action.equals("stop")) {
                release();
            } else if (next == id && action.equals("tail")) {
                beginTail(cmd);
            } else if (next == id && player == null && incoming != null) {
                if (action.equals("pause") || action.equals("play")) {
                    incoming.put("paused", action.equals("pause"));
                    if (tail != null && action.equals("pause")) tail.pause();
                }
            } else if (next == id && player != null) {
                switch (action) {
                    case "play": if (!background) player.play(); break;
                    case "pause": finishBlend(); player.pause(); break;
                    case "seek":
                        finishBlend();
                        if (player.getPlaybackState() == Player.STATE_READY && !player.isCurrentMediaItemSeekable())
                            failure();
                        else player.seekTo(position(cmd));
                        break;
                    case "buffer": buffer.set(cmd.getInt("target")); break;
                }
            }
        } catch (JSONException ignored) {
            // Discard malformed port messages.
        } catch (RuntimeException e) {
            failure();
        }
    }

    private static long position(JSONObject cmd) {
        return Math.max(0, Math.min(864000000L, cmd.optLong("ms")));
    }

    @Override public void onVideoSizeChanged(VideoSize size) {
        if (size.height == 0) return;
        aspect = size.width * size.pixelWidthHeightRatio / size.height;
        resize();
    }

    private final View.OnLayoutChangeListener layout = (v,l,t,r,b,ol,ot,or,ob) -> resize();
    private void resize() {
        int w = frame.getWidth(), h = frame.getHeight();
        if (aspect <= 0 || w == 0 || h == 0) return;
        if (w > h * aspect) w = Math.round(h * aspect);
        else h = Math.round(w / aspect);
        View output = texture != null ? texture : surface;
        ViewGroup.LayoutParams current = output.getLayoutParams();
        if (current.width != w || current.height != h)
            output.setLayoutParams(new FrameLayout.LayoutParams(w, h, Gravity.CENTER));
    }

    @Override public void onEvents(Player sender, Player.Events events) {
        if (sender != player || (events.size() == 1 && events.contains(Player.EVENT_VOLUME_CHANGED))) return;
        if (player.getPlayerError() != null) { failure(); return; }
        if (player.getPlaybackState() == Player.STATE_READY) {
            Tracks tracks = player.getCurrentTracks();
            if (!tracks.isTypeSelected(C.TRACK_TYPE_VIDEO)
                    || (tracks.containsType(C.TRACK_TYPE_AUDIO) && !tracks.isTypeSelected(C.TRACK_TYPE_AUDIO))) {
                failure();
                return;
            }
        }
        report();
    }

    private final Runnable tick = this::report;
    private void report() {
        handler.removeCallbacks(tick);
        if (player == null) return;
        try {
            JSONObject state = new JSONObject();
            state.put("id", id);
            state.put("position", player.getCurrentPosition());
            state.put("duration", Math.max(0, player.getDuration()));
            state.put("buffered", player.getBufferedPosition());
            state.put("width", player.getVideoSize().width);
            state.put("height", player.getVideoSize().height);
            state.put("paused", !player.getPlayWhenReady());
            state.put("playing", player.isPlaying());
            state.put("ready", player.getPlaybackState() == Player.STATE_READY);
            state.put("waiting", player.getPlaybackState() == Player.STATE_BUFFERING);
            state.put("ended", player.getPlaybackState() == Player.STATE_ENDED);
            channel.postMessage(new WebMessage(state.toString()));
        } catch (JSONException impossible) { throw new AssertionError(impossible); }
        if (player.isPlaying()) handler.postDelayed(tick, 300);
    }

    private void failure() {
        if (incoming != null && !single) {
            // Some TVs advertise two decoders but fail to allocate the second.
            // Free both and retry the same item on the primary surface only.
            single = lowMemory = true;
            JSONObject retry = incoming;
            handler.post(() -> {
                if (incoming != retry) return;
                handler.removeCallbacks(blend);
                releaseCurrent();
                dropTail();
                started = 0;
                shade(1);
                try { open(retry, true); handler.post(blend); }
                catch (JSONException | RuntimeException e) { failure(); }
            });
            return;
        }
        channel.postMessage(new WebMessage("{\"id\":" + id + ",\"error\":true}"));
        // Do not release a decoder reentrantly while ExoPlayer is notifying listeners.
        ExoPlayer failed = player;
        handler.post(() -> { if (player == failed) release(); });
    }

    void background(boolean value) {
        background = value;
        if (value) {
            if (player != null) { finishBlend(); player.pause(); }
            if (tail != null) tail.pause();
        }
    }

    void suspend() {
        if (player == null) return;
        report();
        channel.postMessage(new WebMessage("{\"id\":" + id + ",\"suspended\":true}"));
        release();
    }

    // The outgoing player is detached from the web timeline but keeps rendering
    // until the new decoder produces frames. Only one outgoing tail can exist.
    private ExoPlayer tail;
    private FrameLayout layer, oldLayer;
    private TextureView texture;
    private final View shade;
    private long deadline, window, started;
    private boolean single, lowMemory;
    private JSONObject incoming;
    private final Runnable blend = this::blendFrame;

    private void beginTail(JSONObject cmd) {
        finishBlend();
        if (player == null || background) { release(); return; }
        handler.removeCallbacks(tick);
        tail = player;
        tail.removeListener(this);
        player = null;
        oldLayer = layer;
        texture = null;
        layer = null;
        window = Math.max(100, Math.min(5000, cmd.optLong("ms")));
        deadline = android.os.SystemClock.elapsedRealtime() + window;
        single = lowMemory || cmd.optBoolean("single") || !frame.isHardwareAccelerated();
        started = 0;
        handler.post(blend);
    }

    private void dropTail() {
        if (tail == null) return;
        tail.release();
        tail = null;
        if (oldLayer != null) frame.removeView(oldLayer);
        else surface.setVisibility(View.GONE);
        oldLayer = null;
    }

    private void finishBlend() {
        handler.removeCallbacks(blend);
        incoming = null;
        dropTail();
        if (layer != null) layer.setAlpha(1);
        if (player != null && player.getVolume() != 1f) player.setVolume(1);
        shade.setVisibility(View.GONE);
    }

    private void shade(float amount) {
        shade.setAlpha(amount);
        shade.setVisibility(amount > 0 ? View.VISIBLE : View.GONE);
    }

    private void blendFrame() {
        long now = android.os.SystemClock.elapsedRealtime();
        if (tail != null) {
            long left = Math.max(0, deadline - now);
            if (tail.getPlaybackState() == Player.STATE_ENDED) left = 0;
            if (single || player == null || !player.isPlaying()) {
                // A slow decoder or a single-decoder TV gets a short dip to black.
                float out = Math.min(1f, (float) left / Math.min(550L, window));
                tail.setVolume(out);
                shade(1 - out);
                if (left == 0) {
                    dropTail();
                    started = 0;
                    if (single && incoming != null) {
                        try { open(incoming, true); }
                        catch (JSONException | RuntimeException e) { failure(); return; }
                    }
                    if (incoming == null) { finishBlend(); return; }
                }
            } else {
                if (started == 0) {
                    started = now;
                    android.util.Log.i("LMS", "Playlist overlap started");
                }
                float t = Math.min(1f, (float)(now - started) / Math.max(1L,deadline - started));
                if (left == 0) t = 1;
                shade(0);
                layer.setAlpha(t);
                player.setVolume(t);
                tail.setVolume(1 - t);
                if (t >= 1) { finishBlend(); return; }
            }
        } else if (player != null && player.isPlaying()) {
            if (started == 0) started = now;
            float t = Math.min(1f, (now - started) / 400f);
            if (layer != null) layer.setAlpha(1);
            shade(1 - t);
            player.setVolume(t);
            if (t >= 1) { finishBlend(); return; }
        } else if (now > deadline + 10000) { finishBlend(); return; }
        handler.postDelayed(blend, 16);
    }

    private void open(JSONObject cmd, boolean fading) throws JSONException {
        String path = cmd.getString("url");
        if (!path.startsWith("/file?p=") && !path.startsWith("/stream?p=")) {
            failure();
            return;
        }
        buffer = new Buffer(cmd.optInt("target", 15));
        aspect = 0;
        player = new ExoPlayer.Builder(frame.getContext()).setLoadControl(buffer).build();
        if (fading) player.setVolume(0);
        player.setAudioAttributes(AudioAttributes.DEFAULT, true);
        player.setHandleAudioBecomingNoisy(true);
        if (tail != null) {
            layer = new FrameLayout(frame.getContext());
            layer.setBackgroundColor(android.graphics.Color.BLACK);
            layer.setAlpha(0);
            texture = new TextureView(frame.getContext());
            layer.addView(texture);
            frame.addView(layer, frame.indexOfChild(shade));
            player.setVideoTextureView(texture);
        } else {
            surface.setVisibility(View.VISIBLE);
            player.setVideoSurfaceView(surface);
        }
        player.addListener(this);
        ProgressiveMediaSource source = new ProgressiveMediaSource.Factory(() -> new LanSource(origin))
            .createMediaSource(MediaItem.fromUri(origin + path));
        player.setMediaSource(source, position(cmd));
        player.prepare();
        player.setPlayWhenReady(!background && !cmd.optBoolean("paused"));
    }

    private void releaseCurrent() {
        handler.removeCallbacks(tick);
        if (player != null) {
            player.removeListener(this);
            player.release();
            player = null;
        }
        if (layer != null) {
            frame.removeView(layer);
            layer = null;
            texture = null;
        } else if (tail == null) surface.setVisibility(View.GONE);
    }

    private void release() {
        handler.removeCallbacksAndMessages(null);
        finishBlend();
        releaseCurrent();
    }

    void close() {
        release();
        frame.removeOnLayoutChangeListener(layout);
        frame.removeView(surface);
        frame.removeView(shade);
        channel.close();
    }
}
