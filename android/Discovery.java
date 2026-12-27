package com.github.hutler.localmediatv;

import java.io.IOException;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

final class Discovery {
    static final int PORT = 40771;

    // Discovery supplies candidates, never permission to load a new WebView origin.
    static String automatic(List<String> found, String saved) {
        return saved != null && (found.isEmpty() || found.contains(saved)) ? saved : null;
    }

    static String parse(String nonce, DatagramPacket response) {
        if (response.getPort() != PORT || !(response.getAddress() instanceof Inet4Address)) return null;
        String data = new String(response.getData(), response.getOffset(), response.getLength(),
                StandardCharsets.US_ASCII);
        String prefix = "LMS/1 " + nonce + " ";
        if (!data.startsWith(prefix)) return null;
        String port = data.substring(prefix.length());
        if (!port.matches("[0-9]{1,5}")) return null;
        // Never follow a host supplied in a packet. Only the local sender can be a candidate.
        return Address.origin(response.getAddress().getHostAddress() + ":" + port);
    }

    static Set<InetAddress> destinations() throws IOException {
        Set<InetAddress> result = new LinkedHashSet<>();
        result.add(InetAddress.getByName("255.255.255.255"));
        try {
            Enumeration<NetworkInterface> all = NetworkInterface.getNetworkInterfaces();
            while (all != null && all.hasMoreElements()) {
                NetworkInterface net = all.nextElement();
                if (!net.isUp() || net.isLoopback() || net.isPointToPoint()) continue;
                for (InterfaceAddress link : net.getInterfaceAddresses()) {
                    if (link.getBroadcast() != null && link.getAddress().isSiteLocalAddress())
                        result.add(link.getBroadcast());
                }
            }
        } catch (IOException | SecurityException ignored) {
            // A restricted network interface list still allows the limited broadcast.
        }
        return result;
    }

    static List<String> find() {
        Set<String> found = new LinkedHashSet<>();
        String nonce = UUID.randomUUID().toString().replace("-", "");
        byte[] query = ("LMS/1 DISCOVER " + nonce).getBytes(StandardCharsets.US_ASCII);
        byte[] buffer = new byte[96];
        try (DatagramSocket socket = new DatagramSocket()) {
            socket.setBroadcast(true);
            Set<InetAddress> targets = destinations();
            for (int attempt = 0; attempt < 2; attempt++) {
                for (InetAddress target : targets) {
                    try {
                        socket.send(new DatagramPacket(query, query.length, target, PORT));
                    } catch (IOException ignored) {}
                }
                long deadline = System.nanoTime() + 550_000_000L;
                while (found.size() < 12 && !Thread.currentThread().isInterrupted()) {
                    long remaining = deadline - System.nanoTime();
                    if (remaining <= 0) break;
                    socket.setSoTimeout((int)(remaining / 1_000_000L) + 1);
                    DatagramPacket packet = new DatagramPacket(buffer, buffer.length);
                    try {
                        socket.receive(packet);
                    } catch (SocketTimeoutException done) { break; }
                    String server = parse(nonce, packet);
                    if (server != null) found.add(server);
                }
                if (!found.isEmpty() || Thread.currentThread().isInterrupted()) break;
            }
        } catch (IOException | SecurityException ignored) {}
        return new ArrayList<>(found);
    }
}
