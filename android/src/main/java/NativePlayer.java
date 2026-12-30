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
                release();
                id = next;
                String path = cmd.getString("url");
                if (!path.startsWith("/file?p=") && !path.startsWith("/stream?p=")) {
                    failure();
                    return;
                }
                buffer = new Buffer(cmd.optInt("target", 15));
                surface.setVisibility(View.VISIBLE);
                player = new ExoPlayer.Builder(frame.getContext()).setLoadControl(buffer).build();
                player.setAudioAttributes(AudioAttributes.DEFAULT, true);
                player.setHandleAudioBecomingNoisy(true);
                player.setVideoSurfaceView(surface);
                player.addListener(this);
                ProgressiveMediaSource source = new ProgressiveMediaSource.Factory(() -> new LanSource(origin))
                    .createMediaSource(MediaItem.fromUri(origin + path));
                player.setMediaSource(source, position(cmd));
                player.prepare();
                player.setPlayWhenReady(!background && !cmd.optBoolean("paused"));
            } else if (next == id && player != null) {
                switch (action) {
                    case "play": if (!background) player.play(); break;
                    case "pause": player.pause(); break;
                    case "seek":
                        if (player.getPlaybackState() == Player.STATE_READY && !player.isCurrentMediaItemSeekable())
                            failure();
                        else player.seekTo(position(cmd));
                        break;
                    case "buffer": buffer.set(cmd.getInt("target")); break;
                    case "stop": release(); break;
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
        ViewGroup.LayoutParams current = surface.getLayoutParams();
        if (current.width != w || current.height != h)
            surface.setLayoutParams(new FrameLayout.LayoutParams(w, h, Gravity.CENTER));
    }

    @Override public void onEvents(Player sender, Player.Events events) {
        if (sender != player) return;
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
        channel.postMessage(new WebMessage("{\"id\":" + id + ",\"error\":true}"));
        // Do not release a decoder reentrantly while ExoPlayer is notifying listeners.
        ExoPlayer failed = player;
        handler.post(() -> { if (player == failed) release(); });
    }

    void background(boolean value) {
        background = value;
        if (value && player != null) player.pause();
    }

    void suspend() {
        if (player == null) return;
        report();
        channel.postMessage(new WebMessage("{\"id\":" + id + ",\"suspended\":true}"));
        release();
    }

    private void release() {
        handler.removeCallbacksAndMessages(null);
        if (player != null) {
            player.removeListener(this);
            player.release();
            player = null;
        }
        surface.setVisibility(View.GONE);
    }

    void close() {
        release();
        frame.removeOnLayoutChangeListener(layout);
        frame.removeView(surface);
        channel.close();
    }
}
