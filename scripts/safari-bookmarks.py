"""Build an offline Safari bookmarks file from display names and DNS names only."""
import argparse
from html import escape
from pathlib import Path
import re
import unicodedata


def render(devices):
    lines = ['<!DOCTYPE NETSCAPE-Bookmark-file-1>',
             '<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">',
             '<TITLE>IPv6 DDNS</TITLE>', '<H1>IPv6 DDNS</H1>',
             '<DL><p>', '<DT><H3>IPv6 DDNS</H3>', '<DL><p>']
    seen = set()
    for label, domain in devices:
        domain = domain.lower()
        if (not label.strip() or len(label) > 80 or any(
                unicodedata.category(c).startswith("C") for c in label)
                or len(domain) > 253 or "." not in domain or domain.split(".")[-1].isdigit()
                or not all(re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", part)
                           for part in domain.split("."))):
            raise ValueError("Invalid device label or DNS name")
        if domain not in seen:
            lines.append(f'<DT><A HREF="https://{domain}:8443/">{escape(label)}</A>')
            seen.add(domain)
    return "\n".join(lines + ["</DL><p>", "</DL><p>", ""])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--device", nargs=2, action="append", required=True, metavar=("LABEL", "DNS"))
    args = parser.parse_args()
    data = render(args.device)
    with args.output.open("x", encoding="utf-8") as f:
        f.write(data)
