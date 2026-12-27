package com.github.hutler.localmediatv;

import java.io.*;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;

// HTTP is only a transport. The version in the headers is an untrusted hint.
final class UpdateSource {
    static final String MIME = "application/vnd.android.package-archive";
    private static final int LIMIT = 8 * 1024 * 1024;
    final int code;
    final String version;
    private final String origin;

    private UpdateSource(String origin, int code, String version) {
        this.origin = origin;
        this.code = code;
        this.version = version;
    }

    private static HttpURLConnection open(String server, String method) throws IOException {
        String explicit = server.indexOf(':', 7) < 0 ? server + ":80" : server;
        if (!server.equals(Address.origin(explicit))) throw new IOException("Invalid LAN origin");
        HttpURLConnection c = (HttpURLConnection) new URL(server + "/LocalMediaTV.apk")
                .openConnection(Proxy.NO_PROXY);
        c.setRequestMethod(method);
        c.setInstanceFollowRedirects(false);
        c.setUseCaches(false);
        c.setRequestProperty("Accept-Encoding", "identity");
        c.setConnectTimeout(2500);
        c.setReadTimeout(4000);
        return c;
    }

    private static boolean ok(HttpURLConnection c) throws IOException {
        return c.getResponseCode() == 200 && MIME.equalsIgnoreCase(c.getContentType());
    }

    static UpdateSource check(String origin, long installed) throws IOException {
        HttpURLConnection c = open(origin, "HEAD");
        try {
            if (!ok(c)) return null;
            int code = c.getHeaderFieldInt("X-LocalMediaTV-Code", -1);
            String name = c.getHeaderField("X-LocalMediaTV-Version");
            if (code <= installed || name == null || !name.matches("[0-9]{1,6}(\\.[0-9]{1,6}){1,3}"))
                return null;
            return new UpdateSource(origin, code, name);
        } finally {
            c.disconnect();
        }
    }

    void download(File file) throws IOException {
        HttpURLConnection c = open(origin, "GET");
        try {
            if (!ok(c) || code != c.getHeaderFieldInt("X-LocalMediaTV-Code", -1)
                    || !version.equals(c.getHeaderField("X-LocalMediaTV-Version")))
                throw new IOException("Update changed");
            long length = c.getContentLengthLong();
            if (length <= 0 || length > LIMIT) throw new IOException("Invalid length");
            long start = System.nanoTime();
            try (InputStream input = c.getInputStream(); OutputStream out = new FileOutputStream(file)) {
                byte[] buffer = new byte[16384];
                for (int n; (n = input.read(buffer)) != -1;) {
                    if (Thread.currentThread().isInterrupted() || System.nanoTime() - start > 20_000_000_000L)
                        throw new InterruptedIOException();
                    length -= n;
                    if (length < 0) throw new IOException("Excess data");
                    out.write(buffer, 0, n);
                }
                if (length != 0) throw new IOException("Incomplete APK");
            }
        } finally {
            c.disconnect();
        }
    }
}
