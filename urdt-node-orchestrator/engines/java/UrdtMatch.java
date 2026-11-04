// Java (java.util.regex) engine for URDT.
// Reads one JSON request on stdin, writes one JSON reply on stdout.
// Protocol: {"pattern","flags","target"} -> {"isValid","error","matches","truncated"}
// Requires Java 20+ for Pattern.namedGroups(). Indexes are UTF-16, as in Java strings.
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.regex.PatternSyntaxException;

public final class UrdtMatch {
    private static final int MAX_MATCHES = 10_000;

    public static void main(String[] args) throws IOException {
        String input = new String(System.in.readAllBytes(), StandardCharsets.UTF_8);
        Map<String, String> request = parseFlatObject(input);
        String pattern = request.getOrDefault("pattern", "");
        String flags = request.getOrDefault("flags", "");
        String target = request.getOrDefault("target", "");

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
            int index = Math.max(e.getIndex(), 0);
            System.out.println("{\"isValid\":false,\"error\":{\"message\":" + quote(e.getDescription())
                    + ",\"index\":" + index + "},\"matches\":[],\"truncated\":false}");
            return;
        }

        List<String> names = new ArrayList<>(new TreeMap<>(compiled.namedGroups()).keySet());
        Matcher matcher = compiled.matcher(target);
        StringBuilder matches = new StringBuilder();
        int count = 0;
        boolean truncated = false;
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
        System.out.println("{\"isValid\":true,\"error\":null,\"matches\":[" + matches + "],\"truncated\":" + truncated + "}");
    }

    // Reads a flat JSON object whose values are all strings (the only shape this protocol sends).
    private static Map<String, String> parseFlatObject(String json) {
        Map<String, String> out = new java.util.HashMap<>();
        int i = json.indexOf('{') + 1;
        while (i > 0 && i < json.length()) {
            int keyStart = json.indexOf('"', i);
            if (keyStart < 0) break;
            int[] key = readString(json, keyStart);
            String name = json.substring(keyStart + 1, key[0]);
            int colon = json.indexOf(':', key[1]);
            int valueStart = json.indexOf('"', colon + 1);
            int[] value = readString(json, valueStart);
            out.put(name, unescape(json.substring(valueStart + 1, value[0])));
            i = value[1];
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
