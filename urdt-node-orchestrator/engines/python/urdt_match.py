"""Python (re) engine for URDT. Reads one JSON request on stdin, writes one JSON reply.

Protocol: {"pattern", "flags", "target"} -> {"isValid", "error", "matches", "truncated"}
Indexes are UTF-16 code units so they match JavaScript strings.
"""
import json
import re
import sys

MAX_MATCHES = 10_000
FLAG_BITS = {"i": re.IGNORECASE, "m": re.MULTILINE, "s": re.DOTALL, "x": re.VERBOSE}


def reply(payload):
    sys.stdout.write(json.dumps(payload))


def main():
    req = json.loads(sys.stdin.read())
    flags = 0
    for f in req["flags"]:
        flags |= FLAG_BITS.get(f, 0)

    try:
        rx = re.compile(req["pattern"], flags)
    except re.error as err:
        reply({"isValid": False, "error": {"message": err.msg, "index": err.pos or 0},
               "matches": [], "truncated": False})
        return

    target = req["target"]
    matches, truncated = [], False
    for m in rx.finditer(target):
        if len(matches) == MAX_MATCHES:
            truncated = True
            break
        utf16_index = len(target[:m.start()].encode("utf-16-le")) // 2
        matches.append({"value": m.group(0), "index": utf16_index, "groups": m.groupdict()})
    reply({"isValid": True, "error": None, "matches": matches, "truncated": truncated})


if __name__ == "__main__":
    main()
