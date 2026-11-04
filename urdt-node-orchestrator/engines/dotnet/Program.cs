// .NET (System.Text.RegularExpressions) engine for URDT.
// Reads one JSON request on stdin, writes one JSON reply on stdout.
// Protocol: {"pattern","flags","target"} -> {"isValid","error","matches","truncated"}
using System.Text.Json;
using System.Text.RegularExpressions;

const int MaxMatches = 10_000;

var json = new JsonSerializerOptions { PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
var request = JsonSerializer.Deserialize<Request>(Console.In.ReadToEnd(), json)!;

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

Regex regex;
try
{
    regex = new Regex(request.pattern, options);
}
catch (RegexParseException e)
{
    Reply(new { isValid = false, error = new { message = e.Message, index = e.Offset }, matches = Array.Empty<object>(), truncated = false });
    return;
}

var names = regex.GetGroupNames().Where(n => !int.TryParse(n, out _)).ToArray();
var matches = new List<object>();
var truncated = false;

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

Reply(new { isValid = true, error = (object?)null, matches, truncated });

void Reply(object payload) => Console.Out.Write(JsonSerializer.Serialize(payload, json));

record Request(string pattern, string flags, string target);
