"""Render and read release verification records. Only `baseline` contacts GitHub (via gh, read-only)."""

import argparse
import json
import re
import subprocess
import sys

CRATES = (
    "xgpui-luma",
    "xgpui-luma-color",
    "xgpui-luma-look-radix",
    "xgpui-luma-look-shadcn",
    "xgpui-luma-plot",
)
OK = ("published-verified", "already-published")
TAG = re.compile(r"^release-\d{4}-\d{2}-\d{2}-[0-9a-f]{12}$")
ROW = re.compile(r"^\|\s*`?([\w-]+)`?\s*\|\s*([^|\s]+)\s*\|\s*([\w-]+)\s*\|\s*$", re.M)
SUPERSEDED = re.compile(r"\b(incomplete|superseded)\b", re.I)


def table(report):
    """Markdown verification table: every crate with its actual result."""
    lines = ["## Registry verification", "", "| Crate | Version | Result |", "| --- | --- | --- |"]
    lines += [f"| `{row['name']}` | {row['version']} | {row['status']} |" for row in report["packages"]]
    return "\n".join(lines) + "\n"


def results(body):
    """Crate name -> (version, result) from the three-column verification table."""
    return {name: (version, result) for name, version, result in ROW.findall(body) if name in CRATES}


def is_complete(body):
    rows = results(body)
    return set(rows) == set(CRATES) and all(result in OK for _, result in rows.values()) and not SUPERSEDED.search(body)


def pick_baseline(releases):
    """Newest release (list is newest first) with a release-YYYY-MM-DD-COMMIT tag and a complete table."""
    return next((tag for tag, body in releases if TAG.match(tag) and is_complete(body)), None)


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def baseline(limit):
    listing = json.loads(gh("release", "list", "--exclude-drafts", "--limit", str(limit), "--json", "tagName"))
    releases = ((item["tagName"], json.loads(gh("release", "view", item["tagName"], "--json", "body"))["body"]) for item in listing)
    return pick_baseline(releases)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    render = commands.add_parser("table", help="print the verification table for a luma-release report.json")
    render.add_argument("report")
    find = commands.add_parser("baseline", help="print the latest completed release tag")
    find.add_argument("--limit", type=int, default=30)
    args = parser.parse_args(argv)
    if args.command == "table":
        with open(args.report, encoding="utf-8") as file:
            sys.stdout.write(table(json.load(file)))
        return 0
    tag = baseline(args.limit)
    if tag is None:
        print("No completed release-YYYY-MM-DD-COMMIT release found; choose the baseline by hand.", file=sys.stderr)
        return 1
    print(tag)
    return 0


if __name__ == "__main__":
    sys.exit(main())
