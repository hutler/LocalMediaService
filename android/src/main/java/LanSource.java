package com.github.hutler.localmediatv;

import android.net.Uri;
import androidx.media3.common.C;
import androidx.media3.datasource.BaseDataSource;
import androidx.media3.datasource.DataSpec;
import java.io.*;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;

// Only the selected server, no redirects, proxy, cookies or manifest-driven subrequests.
final class LanSource extends BaseDataSource {
    private final String origin;
    private HttpURLConnection connection;
    private InputStream input;
    private Uri uri;

    LanSource(String origin) {
        super(true);
        this.origin = origin;
    }

    @Override public long open(DataSpec spec) throws IOException {
        transferInitializing(spec);
        String url = spec.uri.toString();
        if (!url.startsWith(origin + "/file?p=") && !url.startsWith(origin + "/stream?p="))
            throw new IOException("Unexpected source");
        connection = (HttpURLConnection) new URL(url).openConnection(Proxy.NO_PROXY);
        connection.setInstanceFollowRedirects(false);
        connection.setUseCaches(false);
        connection.setConnectTimeout(5000);
        connection.setReadTimeout(30000);
        connection.setRequestProperty("Accept-Encoding", "identity");
        if (spec.position > 0) connection.setRequestProperty("Range", "bytes=" + spec.position + "-");
        int status = connection.getResponseCode();
        if (status != (spec.position > 0 ? 206 : 200))
            throw new IOException("Media response " + status);
        long length = connection.getContentLengthLong();
        input = connection.getInputStream();
        uri = spec.uri;
        transferStarted(spec);
        return length < 0 ? C.LENGTH_UNSET : length;
    }

    @Override public Uri getUri() { return uri; }

    @Override public int read(byte[] data, int offset, int length) throws IOException {
        int n = input.read(data, offset, length);
        if (n > 0) bytesTransferred(n);
        return n;
    }

    @Override public void close() throws IOException {
        try {
            if (input != null) input.close();
        } finally {
            if (connection != null) connection.disconnect();
            connection = null;
            if (input != null) {
                input = null;
                uri = null;
                transferEnded();
            }
        }
    }
}
