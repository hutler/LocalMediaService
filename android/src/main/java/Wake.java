package com.github.hutler.localmediatv;

import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.Proxy;
import java.net.URL;
import java.util.Arrays;

final class Wake {
    static byte[] packet(String mac) {
        if (mac == null || !mac.matches("[0-9a-fA-F]{12}") || mac.equals("000000000000")) return null;
        byte[] data = new byte[102];
        Arrays.fill(data, 0, 6, (byte) 0xff);
        for (int i = 0; i < 6; i++)
            data[6 + i] = (byte) Integer.parseInt(mac.substring(i * 2, i * 2 + 2), 16);
        if ((data[6] & 1) != 0) return null;
        for (int i = 12; i < data.length; i += 6) System.arraycopy(data, 6, data, i, 6);
        return data;
    }

    static void send(String mac) {
        byte[] data = packet(mac);
        if (data == null) return;
        try (DatagramSocket socket = new DatagramSocket()) {
            socket.setBroadcast(true);
            for (InetAddress target : Discovery.destinations()) {
                try { socket.send(new DatagramPacket(data, data.length, target, 9)); }
                catch (IOException ignored) {}
            }
        } catch (IOException | SecurityException ignored) {
            // Wi-Fi may still be reconnecting. The next HTTP probe is authoritative.
        }
    }

    static String probe(String server) throws IOException {
        String explicit = server.indexOf(':', 7) < 0 ? server + ":80" : server;
        if (!server.equals(Address.origin(explicit))) throw new IOException("Invalid LAN origin");
        HttpURLConnection c = (HttpURLConnection) new URL(server + "/").openConnection(Proxy.NO_PROXY);
        try {
            c.setRequestMethod("HEAD");
            c.setRequestProperty("X-LocalMedia-Wake", "1");
            c.setUseCaches(false);
            c.setInstanceFollowRedirects(false);
            c.setConnectTimeout(1200);
            c.setReadTimeout(1800);
            if (c.getResponseCode() != 200) throw new IOException("Unavailable");
            String mac = c.getHeaderField("X-LocalMedia-Mac");
            return packet(mac) != null ? mac : "";
        } finally {
            c.disconnect();
        }
    }
}
