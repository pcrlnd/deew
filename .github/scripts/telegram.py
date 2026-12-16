#!/usr/bin/env python3
"""Telegram build notifications for the Build workflow (stdlib only)."""
import argparse
import html
import http.client
import json
import re
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone

RETRIES = 4
RETRY_WAIT = 10  # seconds

ROWS = [
    ("🪟", "Win", ["deew.exe", "deew-gui.exe", "deew-web.exe"]),
    ("🐧", "Linux", ["deew", "deew-gui", "deew-web"]),
    ("🍎", "macOS", ["deew-macos", "deew-gui-macos.zip", "deew-web-macos"]),
]


class TelegramError(Exception):
    pass


DATE = r"(?: - \d{4}\.\d{2}\.\d{2}\.)?"
CLI_RE = re.compile(rf"^# deew (\S+?){DATE}:$")
GUI_RE = re.compile(rf"^# deew-gui/web (\S+?){DATE}:$")


def parse_changelog(path):
    """The paragraphs of the changelog as (kind, version, lines), kind is "cli" or "gui".

    A paragraph is its heading plus the lines up to the next heading, without trailing blank lines."""
    paragraphs = []
    for line in open(path, encoding="utf-8").read().split("\n"):
        m = CLI_RE.match(line)
        kind = "cli"
        if not m:
            m = GUI_RE.match(line)
            kind = "gui"
        if m:
            paragraphs.append((kind, m.group(1), [line]))
        elif paragraphs:
            paragraphs[-1][2].append(line)
    return [(k, v, "\n".join(lines).rstrip("\n")) for k, v, lines in paragraphs]


def find_paragraph(path, kind, version):
    for k, v, text in parse_changelog(path):
        if k == kind and v == version:
            return text
    return None


def cli_paragraph(version, path="changelog.md"):
    """The whole `# deew X:` paragraph (with its heading), None if missing."""
    return find_paragraph(path, "cli", version)


def gui_paragraph(version, path="changelog.md"):
    """The whole `# deew-gui/web X:` paragraph (with its heading), None if missing."""
    return find_paragraph(path, "gui", version)


def paragraph_items(text):
    """A paragraph without its heading line."""
    return "\n".join(text.split("\n")[1:]).strip("\n")


def built_components(args):
    """[(kind, name, version)] of the components built in this run."""
    out = []
    if args.cli:
        out.append(("cli", "deew", args.version, " (CLI)"))
    if args.gui_web:
        out.append(("gui", "deew-gui/web", args.gui_version, ""))
    return out


def label(name, version, suffix):
    return f"{name} {version}".strip() + suffix if version else name + suffix


def labels(args):
    return [label(n, v, s) for _, n, v, s in built_components(args)]


def title_text(args, esc=lambda t: t, wrap=lambda t: t):
    """"deew 5.7.3 (CLI) and deew-gui/web 1.1.4", every label passed through wrap."""
    return " and ".join(wrap(esc(t)) for t in labels(args))


def verb(args):
    return "are" if len(built_components(args)) > 1 else "is"


def built_platforms(args):
    return "🐧 🪟" + (" 🍎" if args.macos else "")


def reply_markup(args):
    url = f"https://github.com/{args.repo}/blob/main/changelog.md"
    return {"inline_keyboard": [[{"text": "Changelog", "url": url}]]}


def read_versions(path):
    if not path:
        return {}
    try:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
    except (OSError, ValueError):
        return {}
    return data if isinstance(data, dict) else {}


def format_time(value):
    """"2026-11-29T23:10:00Z" -> "2026-11-29 23:10 UTC", "" when missing or unreadable."""
    if not isinstance(value, str) or not value:
        return ""
    try:
        t = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return ""
    if t.tzinfo is not None:
        t = t.astimezone(timezone.utc)
    return t.strftime("%Y-%m-%d %H:%M UTC")


def duration(started_at):
    start = datetime.fromisoformat(started_at.replace("Z", "+00:00"))
    if start.tzinfo is None:
        start = start.replace(tzinfo=timezone.utc)
    secs = max(0, int((datetime.now(timezone.utc) - start).total_seconds()))
    h, rem = divmod(secs, 3600)
    m, s = divmod(rem, 60)
    out = (f"{h}h " if h else "") + (f"{m}m " if h or m else "") + f"{s}s"
    return out


def read_assets(value):
    try:
        with open(value, encoding="utf-8") as f:
            names = f.read().splitlines()
    except OSError:
        names = value.split(",")
    return {n.strip() for n in names if n.strip()}


def build_time(args):
    return f"🔨 Build time: {duration(args.started_at)}"


def start_text(args):
    return (
        f"🔨 Build started for {title_text(args, html.escape, lambda t: f'<b>{t}</b>')}\n"
        f"{built_platforms(args)}\n"
        f'<a href="{html.escape(args.run_url)}">Open the run</a>'
    )


def md_escape(text):
    return "".join("\\" + c if c in "[]()|*_`\\" else c for c in text)


def binaries_table(args, assets):
    """The markdown table of the release's binaries, or "" when there are none."""
    base = f"https://github.com/{args.repo}/releases"
    rows = []
    for emoji, label, names in ROWS:
        if not any(n in assets for n in names):
            continue
        cells = [
            f"[{md_escape(n)}]({base}/download/{args.version}/{n})" if n in assets else "-"
            for n in names
        ]
        rows.append(f"| {emoji} **{label}** | " + " | ".join(cells) + " |")
    if not rows:
        return ""
    return "| | CLI | GUI | Web |\n|:--|:--|:--|:--|\n" + "\n".join(rows) + "\n"


INSTALL_TITLE = "Install or update (latest release)"
INSTALL_WIN = "Win (PowerShell):<br>`irm https://deew.app/install.ps1 {pipe} iex`"
INSTALL_UNIX = "Linux / macOS:<br>`curl -fsSL https://deew.app/install {pipe} sh`"
INSTALL_NOTE = (
    "Adds deew to PATH, for the GUI it creates Desktop/Start Menu shortcuts on Windows, "
    "app menu entry on Linux, the app in Applications on macOS. "
    "The GUI and the Web UI are optional."
)


def install_table(escape_pipe):
    """The markdown table with the install commands; GitHub needs the pipes escaped."""
    pipe = "\\|" if escape_pipe else "|"
    cell = "<br>".join([INSTALL_WIN, INSTALL_UNIX, INSTALL_NOTE]).replace("{pipe}", pipe)
    return f"| {INSTALL_TITLE} |\n|:--|\n| {cell} |\n"


def notes_block(name, version, suffix, built, text):
    head = f"{name} {version}{suffix}"
    when = format_time(built)
    if when:
        head += f" - {when}"
    block = head
    if text:
        items = paragraph_items(text)
        block += f"\n<details><summary>changelog</summary>\n\n{items}\n\n</details>"
    return block


def release_notes(args):
    table = binaries_table(args, read_assets(args.assets))
    versions = read_versions(args.versions_json)
    built = versions.get("built")
    if not isinstance(built, dict):
        built = {}
    blocks = []
    cli_version = versions.get("deew")
    if cli_version:
        blocks.append(
            notes_block("deew", cli_version, " (CLI)", built.get("deew"),
                        cli_paragraph(cli_version, args.changelog))
        )
    gui_version = versions.get("deew-gui")
    if gui_version:
        blocks.append(
            notes_block("deew-gui/web", gui_version, "", built.get("gui-web"),
                        gui_paragraph(gui_version, args.changelog))
        )
    table += ("\n" if table else "") + install_table(True)
    return table + "\n" + "\n\n".join(blocks) + ("\n" if blocks else "")


def done_markdown(args):
    base = f"https://github.com/{args.repo}/releases"
    assets = read_assets(args.assets)
    out = (
        f"✅ **[{md_escape(title_text(args))}]({base}/tag/{args.version})**"
        f" {verb(args)} out!\n\n" + (f"{build_time(args)}\n\n" if args.started_at else "")
    )
    table = binaries_table(args, assets)
    if table:
        out += table + "\n"
    out += install_table(False)
    return out.rstrip("\n")


def post_once(token, method, body, content_type):
    req = urllib.request.Request(
        f"https://api.telegram.org/bot{token}/{method}",
        data=body,
        headers={"Content-Type": content_type},
    )
    try:
        urllib.request.urlopen(req, timeout=60).read()
    except urllib.error.HTTPError as e:
        try:
            desc = json.loads(e.read()).get("description", "")
        except Exception:
            desc = ""
        raise TelegramError(f"Telegram error (HTTP {e.code}): {desc}") from None
    except (OSError, http.client.HTTPException) as e:
        why = getattr(e, "reason", None) or str(e) or type(e).__name__
        raise TelegramError(f"Telegram request failed: {why}") from None


def post(token, method, body, content_type):
    """post_once, retried RETRIES times, RETRY_WAIT seconds apart."""
    for attempt in range(RETRIES + 1):
        try:
            return post_once(token, method, body, content_type)
        except TelegramError as e:
            if attempt == RETRIES:
                raise
            print(
                f"Warning: {method} failed, retrying in {RETRY_WAIT} s ({attempt + 1}/{RETRIES}): {e}",
                file=sys.stderr,
            )
            time.sleep(RETRY_WAIT)


def send_rich(args, markdown):
    body = json.dumps(
        {
            "chat_id": args.chat,
            "rich_message": {"markdown": markdown},
            "reply_markup": reply_markup(args),
        }
    ).encode()
    post(args.token, "sendRichMessage", body, "application/json")


def main():
    try:
        run()
    except TelegramError as e:
        sys.exit(str(e))


def run():
    p = argparse.ArgumentParser()
    p.add_argument("command", choices=["start", "done", "notes"])
    p.add_argument("--token", default="")
    p.add_argument("--chat", default="")
    p.add_argument("--version", required=True, help="CLI version, the release tag")
    p.add_argument("--gui-version", default="")
    p.add_argument("--versions-json", default="")
    for flag in ("cli", "gui-web", "macos"):
        p.add_argument(f"--{flag}", default=False, type=lambda s: s == "true")
    p.add_argument("--run-url", default="")
    p.add_argument("--started-at", default="")
    p.add_argument("--assets", default="")
    p.add_argument("--repo", default="")
    p.add_argument("--changelog", default="changelog.md")
    p.add_argument("--dry-run", action="store_true")
    args = p.parse_args()

    if args.command == "notes":
        sys.stdout.write(release_notes(args))
        return

    if args.command == "start":
        text = start_text(args)
        if args.dry_run:
            print(text)
            return
        body = json.dumps(
            {
                "chat_id": args.chat,
                "text": text,
                "parse_mode": "HTML",
                "link_preview_options": {"is_disabled": True},
            }
        ).encode()
        post(args.token, "sendMessage", body, "application/json")
        return

    markdown = done_markdown(args)
    if args.dry_run:
        print(markdown)
        print(f"[button: Changelog -> {reply_markup(args)['inline_keyboard'][0][0]['url']}]")
        return
    send_rich(args, markdown)


if __name__ == "__main__":
    main()
