#!/usr/bin/env python3
"""Shrinks an InnerTube JSON response into a test fixture.

Drops tracking and menu subtrees the parsers never read, keeps the responseContext parameters that
say whether the request was signed in. With --sanitize, a private library can be committed: ids
become placeholders, every other string that is not an enum value, a number or kept wording
(durations, separators, counts, item kinds) becomes "Text N", including opaque base64 fields such as
`params` that hide real video ids, and the owner's name blocks (facepile, microformat) are dropped.
Placeholders already in the input stay as they are, so a fixture can be sanitized again in place.

Usage: trim_fixture.py IN OUT [--sanitize]
"""
import json
import re
import sys

DROP = {"trackingParams", "clickTrackingParams", "menu", "loggingContext", "accessibility",
        "accessibilityData", "overlay", "visitorData", "responseId", "frameworkUpdates",
        "loggingDirectives", "mainAppWebResponseContext", "webResponseContextExtensionData"}
ID_KEYS = {"browseId", "playlistId", "videoId", "playlistSetVideoId", "token", "continuation"}
ID_PREFIXES = ("VLPL", "VLRDCLAK", "VLRDTMAK", "VLRDPN", "VL", "PL", "RDAMVM", "RD", "UC", "MPRE", "FE")
KEEP_IDS = {"VLLM", "VLSE", "FEmusic_liked_playlists"}
PRIVATE = {"facepile", "microformat"}
PLACEHOLDER = re.compile(r"^(Text \d+|https://example\.invalid/thumb/\d+\.jpg|[A-Z_]*id\d{4})$")
ENUM_OR_NUMBER = re.compile(r"^([A-Z][A-Z0-9_]*|\d+)$")
KEEP_SIGNALS = {"logged_in"}
KEEP_TEXT = re.compile(r"^((\d+ (hr|hrs|hour|hours|min|mins|minutes|sec|secs|seconds)\s*)+( left)?|Episode|Podcast|\s*•\s*|\s*&\s*|,\s*|\d+:\d{2}(:\d{2})?|[\d.,]+[KMB]? (plays|views|songs|tracks)|Song|Video|Playlist|Album|Albums|Single|EP)$")


def fake_id(value, ids):
    if value in KEEP_IDS or PLACEHOLDER.match(value):
        return value
    if value not in ids:
        prefix = next((p for p in ID_PREFIXES if value.startswith(p)), "")
        ids[value] = f"{prefix}id{len(ids) + 1:04d}"
    return ids[value]


def scrub(value, counter):
    if not value or PLACEHOLDER.match(value) or ENUM_OR_NUMBER.match(value) or KEEP_TEXT.match(value):
        return value
    counter[0] += 1
    return f"Text {counter[0]}"


def trim(node, sanitize, counter, ids=None):
    ids = {} if ids is None else ids
    if isinstance(node, dict):
        out = {}
        for key, value in node.items():
            if key in DROP or (sanitize and key in PRIVATE):
                continue
            if sanitize and (key in ID_KEYS or key.lower().endswith("token")) and isinstance(value, str):
                out[key] = fake_id(value, ids)
                continue
            if sanitize and key == "url" and isinstance(value, str) and value.startswith("http"):
                counter[0] += 1
                out[key] = f"https://example.invalid/thumb/{counter[0]}.jpg"
                continue
            if sanitize and isinstance(value, str):
                out[key] = scrub(value, counter)
                continue
            out[key] = trim(value, sanitize, counter, ids)
        return out
    if isinstance(node, list):
        return [trim(item, sanitize, counter, ids) for item in node]
    if sanitize and isinstance(node, str):
        return scrub(node, counter)
    return node


def main():
    src, dst = sys.argv[1], sys.argv[2]
    sanitize = "--sanitize" in sys.argv[3:]
    data = json.load(open(src))
    context = data.get("responseContext", {})
    # New placeholders continue after those already in the input, so none repeats an old one.
    used = [int(n) for n in re.findall(r"Text (\d+)", json.dumps(data, ensure_ascii=False))]
    trimmed = trim(data, sanitize, [max(used, default=0)])
    if context:
        services = context.get("serviceTrackingParams", [])
        if sanitize:
            services = [
                {"service": s.get("service"), "params": [p for p in s.get("params", []) if p.get("key") in KEEP_SIGNALS]}
                for s in services
            ]
        trimmed["responseContext"] = {"serviceTrackingParams": services}
    json.dump(trimmed, open(dst, "w"), ensure_ascii=False, separators=(",", ":"))


if __name__ == "__main__":
    main()
