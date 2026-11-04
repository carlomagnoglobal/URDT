// Java (java.util.regex) engine for URDT, run as a persistent helper.
//
// Protocol: writes {"ready":true} once started, then reads one JSON request per
// line on stdin and writes one JSON reply per line on stdout:
//   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated"}
// Requires Java 20+ for Pattern.namedGroups(). Indexes are UTF-16, as in Java strings.
//
// java.util.regex has no timeout, so the matcher reads its input through
// DeadlineCharSequence, which throws once the deadline passes. A runaway match
// fails cleanly and this process keeps running.
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.regex.PatternSyntaxException;

public final class UrdtMatch {
    private static final int MAX_MATCHES = 10_000;

    public static void main(String[] args) throws IOException {
        PrintStream out = new PrintStream(System.out, false, StandardCharsets.UTF_8);
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        out.print("{\"ready\":true}\n");
        out.flush();
        String line;
        while ((line = in.readLine()) != null) {
            if (line.isBlank()) continue;
            String reply;
            try {
                reply = handle(parseFlatObject(line));
            } catch (RuntimeException e) {
                reply = invalid("helper error: " + e, null, false);
            }
            out.print(reply);
            out.print('\n');
            out.flush();
        }
    }

    private static String handle(Map<String, String> request) {
        String pattern = request.getOrDefault("pattern", "");
        String flags = request.getOrDefault("flags", "");
        String target = request.getOrDefault("target", "");
        long timeoutMs = parseTimeout(request.get("timeoutMs"));

        int bits = 0;
        for (char flag : flags.toCharArray()) {
            switch (flag) {
                case 'i' -> bits |= Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE;
                case 'm' -> bits |= Pattern.MULTILINE;
                case 's' -> bits |= Pattern.DOTALL;
                case 'x' -> bits |= Pattern.COMMENTS;
                default -> { }
            }
        }

        Pattern compiled;
        try {
            compiled = Pattern.compile(pattern, bits);
        } catch (PatternSyntaxException e) {
            return invalid(e.getDescription(), e.getIndex() >= 0 ? e.getIndex() : null, false);
        }

        List<String> names = new ArrayList<>(new TreeMap<>(compiled.namedGroups()).keySet());
        Matcher matcher = compiled.matcher(new DeadlineCharSequence(target, System.nanoTime() + timeoutMs * 1_000_000L));
        StringBuilder matches = new StringBuilder();
        int count = 0;
        boolean truncated = false;
        try {
            while (matcher.find()) {
                if (count == MAX_MATCHES) {
                    truncated = true;
                    break;
                }
                if (count > 0) matches.append(',');
                matches.append("{\"value\":").append(quote(matcher.group()))
                        .append(",\"index\":").append(matcher.start())
                        .append(",\"groups\":{");
                for (int i = 0; i < names.size(); i++) {
                    String name = names.get(i);
                    if (i > 0) matches.append(',');
                    String value = matcher.group(name);
                    matches.append(quote(name)).append(':').append(value == null ? "null" : quote(value));
                }
                matches.append("}}");
                count++;
            }
        } catch (DeadlineExceeded e) {
            return invalid("execution exceeded " + timeoutMs + "ms (possible catastrophic backtracking)", null, true);
        }
        return "{\"isValid\":true,\"error\":null,\"matches\":[" + matches + "],\"truncated\":" + truncated + "}";
    }

    private static long parseTimeout(String raw) {
        try {
            long value = raw == null ? 200 : Long.parseLong(raw.trim());
            return value > 0 ? value : 200;
        } catch (NumberFormatException e) {
            return 200;
        }
    }

    /** {@code index} is null when Java gives no position. */
    private static String invalid(String message, Integer index, boolean timedOut) {
        return "{\"isValid\":false,\"error\":{\"message\":" + quote(message) + ",\"index\":" + (index == null ? "null" : index)
                + "},\"matches\":[],\"truncated\":false,\"timedOut\":" + timedOut + "}";
    }

    /** Thrown from charAt once the deadline passes, unwinding the matcher. */
    private static final class DeadlineExceeded extends RuntimeException {
        DeadlineExceeded() {
            super(null, null, false, false);
        }
    }

    /** The target text, read through a deadline check. */
    private static final class DeadlineCharSequence implements CharSequence {
        private final String text;
        private final long deadlineNanos;
        private int reads;

        DeadlineCharSequence(String text, long deadlineNanos) {
            this.text = text;
            this.deadlineNanos = deadlineNanos;
        }

        @Override
        public char charAt(int index) {
            // Checking the clock every 4096 reads keeps the overhead negligible.
            if ((++reads & 0xFFF) == 0 && System.nanoTime() > deadlineNanos) {
                throw new DeadlineExceeded();
            }
            return text.charAt(index);
        }

        @Override
        public int length() {
            return text.length();
        }

        @Override
        public CharSequence subSequence(int start, int end) {
            return text.subSequence(start, end);
        }

        @Override
        public String toString() {
            return text;
        }
    }

    // Reads a flat JSON object whose values are strings or numbers (the only shapes this protocol sends).
    private static Map<String, String> parseFlatObject(String json) {
        Map<String, String> out = new HashMap<>();
        int i = json.indexOf('{') + 1;
        while (i > 0 && i < json.length()) {
            int keyStart = json.indexOf('"', i);
            if (keyStart < 0) break;
            int[] key = readString(json, keyStart);
            String name = json.substring(keyStart + 1, key[0]);
            int pos = json.indexOf(':', key[1]) + 1;
            while (pos < json.length() && Character.isWhitespace(json.charAt(pos))) pos++;
            if (pos < json.length() && json.charAt(pos) == '"') {
                int[] value = readString(json, pos);
                out.put(name, unescape(json.substring(pos + 1, value[0])));
                i = value[1];
            } else {
                int end = pos;
                while (end < json.length() && json.charAt(end) != ',' && json.charAt(end) != '}') end++;
                out.put(name, json.substring(pos, end).trim());
                i = end;
            }
        }
        return out;
    }

    // Returns {indexOfClosingQuote, indexAfterClosingQuote} for the string starting at `start`.
    private static int[] readString(String s, int start) {
        int i = start + 1;
        while (i < s.length()) {
            char c = s.charAt(i);
            if (c == '\\') i += 2;
            else if (c == '"') return new int[] {i, i + 1};
            else i++;
        }
        throw new IllegalArgumentException("unterminated string in request");
    }

    private static String unescape(String raw) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < raw.length(); i++) {
            char c = raw.charAt(i);
            if (c != '\\') { sb.append(c); continue; }
            char next = raw.charAt(++i);
            switch (next) {
                case 'n' -> sb.append('\n');
                case 'r' -> sb.append('\r');
                case 't' -> sb.append('\t');
                case 'b' -> sb.append('\b');
                case 'f' -> sb.append('\f');
                case 'u' -> { sb.append((char) Integer.parseInt(raw.substring(i + 1, i + 5), 16)); i += 4; }
                default -> sb.append(next);
            }
        }
        return sb.toString();
    }

    // JSON string literal, escaping everything outside printable ASCII.
    private static String quote(String s) {
        StringBuilder sb = new StringBuilder("\"");
        for (char c : s.toCharArray()) {
            switch (c) {
                case '"' -> sb.append("\\\"");
                case '\\' -> sb.append("\\\\");
                case '\n' -> sb.append("\\n");
                case '\r' -> sb.append("\\r");
                case '\t' -> sb.append("\\t");
                default -> {
                    if (c < 0x20 || c > 0x7e) sb.append(String.format("\\u%04x", (int) c));
                    else sb.append(c);
                }
            }
        }
        return sb.append('"').toString();
    }
}
