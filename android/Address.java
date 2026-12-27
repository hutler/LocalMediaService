package com.github.hutler.localmediatv;

import java.util.regex.Matcher;
import java.util.regex.Pattern;

// Only literal home-network IPv4 addresses. No hostnames, credentials or paths.
final class Address {
    private static final Pattern SERVER = Pattern.compile(
        "(?:http://)?([0-9]{1,3}(?:\\.[0-9]{1,3}){3})(?::([0-9]{1,5}))?/?");

    static String origin(String input) {
        Matcher match = SERVER.matcher(input.trim());
        if (!match.matches()) return null;
        String[] parts = match.group(1).split("\\.");
        for (String part : parts) {
            if ((part.length() > 1 && part.startsWith("0")) || Integer.parseInt(part) > 255)
                return null;
        }
        int a = Integer.parseInt(parts[0]), b = Integer.parseInt(parts[1]);
        if (!(a == 10 || (a == 192 && b == 168) || (a == 172 && b >= 16 && b <= 31)))
            return null;
        int port = match.group(2) == null ? 8080 : Integer.parseInt(match.group(2));
        if (port == 0 || port > 65535) return null;
        return "http://" + match.group(1) + (port == 80 ? "" : ":" + port);
    }
}
