package com.github.hutler.localmediatv;

import java.io.*;
import java.net.*;
import java.nio.file.Files;
import java.util.Arrays;

// Run with the host JDK. No device or LAN connection is needed.
public final class UpdateSourceTest {
    private static final String SERVER = "http://192.168.1.9:8080";
    private static String version = "0.3.0";
    private static int status = 200, code = 5, size = 3, downloads;
    private static final byte[] DATA = {1, 2, 3};

    private static void require(boolean value) {
        if (!value) throw new AssertionError();
    }

    private static final class Reply extends HttpURLConnection {
        Reply(URL url) { super(url); }
        public void disconnect() {}
        public boolean usingProxy() { return false; }
        public void connect() {}
        public int getResponseCode() {
            require(!getInstanceFollowRedirects() && !getUseCaches());
            require(url.toString().equals(SERVER + "/LocalMediaTV.apk"));
            return status;
        }
        public long getContentLengthLong() { return size; }
        public String getContentType() { return UpdateSource.MIME; }
        public String getHeaderField(String name) {
            if ("X-LocalMediaTV-Version".equals(name)) return version;
            if ("X-LocalMediaTV-Code".equals(name)) return Integer.toString(code);
            return null;
        }
        public InputStream getInputStream() {
            require(method.equals("GET"));
            downloads++;
            return new ByteArrayInputStream(DATA);
        }
    }

    private interface Attempt { void run() throws IOException; }
    private static void rejected(Attempt attempt) {
        try {
            attempt.run();
            throw new AssertionError("Unexpected success");
        } catch (IOException expected) {}
    }

    public static void main(String[] args) throws Exception {
        byte[] packet = Wake.packet("02aAbBccddEF");
        require(packet.length == 102);
        for (int i = 0; i < 6; i++) require(packet[i] == -1);
        for (int i = 6; i < 102; i += 6)
            require(Arrays.equals(Arrays.copyOfRange(packet, i, i + 6),
                    new byte[]{2, -86, -69, -52, -35, -17}));
        for (String invalid : new String[]{null, "", "000000000000", "ffFFFFFFFFFF", "010203040506", "0g0000000000"})
            require(Wake.packet(invalid) == null);
        rejected(() -> Wake.probe("http://example.org"));
        rejected(() -> Wake.probe("http://192.168.1.1:8080/path"));
        String other = Address.origin("192.168.1.10:8080");
        require(other != null);
        require(Discovery.automatic(Arrays.asList(other), null) == null);
        require(Discovery.automatic(Arrays.asList(other), SERVER) == null);
        require(Discovery.automatic(Arrays.asList("http://192.168.1.9:8081"), SERVER) == null);
        require(SERVER.equals(Discovery.automatic(Arrays.asList(other, SERVER), SERVER)));
        require(SERVER.equals(Discovery.automatic(java.util.Collections.emptyList(), SERVER)));
        require(other.equals(Discovery.automatic(Arrays.asList(other), other)));

        URL.setURLStreamHandlerFactory(protocol -> !"http".equals(protocol) ? null : new URLStreamHandler() {
            protected URLConnection openConnection(URL u) { throw new AssertionError(); }
            protected URLConnection openConnection(URL u, Proxy proxy) {
                require(proxy == Proxy.NO_PROXY);
                return new Reply(u);
            }
        });
        rejected(() -> UpdateSource.check("http://example.org", 4));
        rejected(() -> UpdateSource.check(SERVER + "/file", 4));
        require(UpdateSource.check(SERVER, 5) == null);
        require(UpdateSource.check(SERVER, 6) == null);
        status = 302;
        require(UpdateSource.check(SERVER, 4) == null);
        status = 200;
        version = null;
        require(UpdateSource.check(SERVER, 4) == null);
        version = "fake version";
        require(UpdateSource.check(SERVER, 4) == null);
        version = "0.3.0";
        UpdateSource update = UpdateSource.check(SERVER, 4);
        require(update != null && update.code == 5 && downloads == 0);
        File file = File.createTempFile("tv-test-", ".apk");
        try {
            status = 302;
            rejected(() -> update.download(file));
            status = 200;
            code = 6;
            rejected(() -> update.download(file));
            code = 5;
            size = Integer.MAX_VALUE;
            rejected(() -> update.download(file));
            require(downloads == 0);
            size = 4;
            rejected(() -> update.download(file));
            size = 3;
            update.download(file);
            require(Arrays.equals(Files.readAllBytes(file.toPath()), DATA));
        } finally {
            Files.deleteIfExists(file.toPath());
        }
    }
}
