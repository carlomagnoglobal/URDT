// .NET (System.Text.RegularExpressions) engine for URDT, run as a persistent helper.
//
// Protocol: writes {"ready":true} once started, then reads one JSON request per
// line on stdin and writes one JSON reply per line on stdout:
//   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated"}
// The time limit uses .NET's own matchTimeout, so a runaway match fails cleanly
// and this process keeps running.
using System.Text.Json;
using System.Text.RegularExpressions;

const int MaxMatches = 10_000;

var json = new JsonSerializerOptions { PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
var stdout = Console.Out;

void Reply(object payload)
{
    stdout.Write(JsonSerializer.Serialize(payload, json));
    stdout.Write('\n');
    stdout.Flush();
}

// index is null when there is no pattern position (timeouts, helper errors).
object Invalid(string message, int? index = null, bool timedOut = false) =>
    new { isValid = false, error = new { message, index }, matches = Array.Empty<object>(), truncated = false, timedOut };

object Handle(Request request)
{
    var options = RegexOptions.CultureInvariant;
    foreach (var flag in request.flags)
    {
        options |= flag switch
        {
            'i' => RegexOptions.IgnoreCase,
            'm' => RegexOptions.Multiline,
            's' => RegexOptions.Singleline,
            'x' => RegexOptions.IgnorePatternWhitespace,
            _ => RegexOptions.None,
        };
    }

    var timeoutMs = request.timeoutMs > 0 ? request.timeoutMs : 200;
    Regex regex;
    try
    {
        regex = new Regex(request.pattern, options, TimeSpan.FromMilliseconds(timeoutMs));
    }
    catch (RegexParseException e)
    {
        return Invalid(e.Message, e.Offset >= 0 ? e.Offset : null);
    }

    var names = regex.GetGroupNames().Where(n => !int.TryParse(n, out _)).ToArray();
    var matches = new List<object>();
    var truncated = false;
    try
    {
        foreach (Match m in regex.Matches(request.target))
        {
            if (matches.Count == MaxMatches)
            {
                truncated = true;
                break;
            }
            // .NET strings are UTF-16, so m.Index already matches JavaScript indexes.
            var groups = new Dictionary<string, string?>();
            foreach (var name in names)
            {
                var group = m.Groups[name];
                groups[name] = group.Success ? group.Value : null;
            }
            matches.Add(new { value = m.Value, index = m.Index, groups });
        }
    }
    catch (RegexMatchTimeoutException)
    {
        return Invalid($"execution exceeded {timeoutMs}ms (possible catastrophic backtracking)", null, true);
    }

    return new { isValid = true, error = (object?)null, matches, truncated };
}

Reply(new { ready = true });
string? line;
while ((line = Console.In.ReadLine()) != null)
{
    if (string.IsNullOrWhiteSpace(line)) continue;
    object reply;
    try
    {
        reply = Handle(JsonSerializer.Deserialize<Request>(line, json)!);
    }
    catch (Exception e)
    {
        reply = Invalid($"helper error: {e.Message}");
    }
    Reply(reply);
}

record Request(string pattern, string flags, string target, int timeoutMs);
