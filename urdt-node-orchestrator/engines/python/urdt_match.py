"""Python (re) engine for URDT, run as a persistent helper.

Protocol: writes {"ready": true} once started, then reads one JSON request per
line on stdin and writes one JSON reply per line on stdout:
  {"pattern", "flags", "target", "timeoutMs"} -> {"isValid", "error", "matches", "truncated"}
Indexes are UTF-16 code units so they match JavaScript strings. error.index is
null when Python gives no position.

Python's re cannot be interrupted mid-match, so the Node orchestrator enforces
the time limit by killing this process at the deadline; the next request
starts a fresh one.
"""
import json
import re
import sys

MAX_MATCHES = 10_000
FLAG_BITS = {"i": re.IGNORECASE, "m": re.MULTILINE, "s": re.DOTALL, "x": re.VERBOSE}


def utf16_len(text):
    return len(text.encode("utf-16-le")) // 2


def invalid(message, index=None):
    return {"isValid": False, "error": {"message": message, "index": index},
            "matches": [], "truncated": False}


def handle(req):
    flags = 0
    for f in req["flags"]:
        flags |= FLAG_BITS.get(f, 0)

    try:
        rx = re.compile(req["pattern"], flags)
    except re.error as err:
        # err.pos counts code points; convert to UTF-16 units.
        pos = None if err.pos is None else utf16_len(req["pattern"][:err.pos])
        return invalid(err.msg, pos)

    target = req["target"]
    matches, truncated = [], False
    for m in rx.finditer(target):
        if len(matches) == MAX_MATCHES:
            truncated = True
            break
        utf16_index = utf16_len(target[:m.start()])
        matches.append({"value": m.group(0), "index": utf16_index, "groups": m.groupdict()})
    return {"isValid": True, "error": None, "matches": matches, "truncated": truncated}


def main():
    out = sys.stdout
    out.write(json.dumps({"ready": True}) + "\n")
    out.flush()
    while True:
        line = sys.stdin.readline()
        if not line:
            return  # stdin closed: the orchestrator is gone
        if not line.strip():
            continue
        try:
            reply = handle(json.loads(line))
        except Exception as err:  # never let one bad request kill the helper
            reply = invalid(f"helper error: {err}")
        out.write(json.dumps(reply) + "\n")
        out.flush()


if __name__ == "__main__":
    main()
