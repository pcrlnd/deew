#!/usr/bin/env python3
"""Write versions.json for the Build workflow (stdlib only, uses the gh CLI).

versions.json holds the component versions (read by `deew -u`: keys "deew",
"deew-gui", "deew-web") and the UTC build times ("built": {"deew", "gui-web"}).
Components built in this run: version from Cargo.toml, time now. The others
keep version and time from the release being updated, or from the release their
files were copied from.
"""
import argparse
import json
import subprocess
import tomllib
from datetime import datetime, timezone


def cargo_version(path):
    with open(path, "rb") as f:
        return tomllib.load(f)["package"]["version"]


def gh(*args):
    r = subprocess.run(["gh", *args], capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else None


def release_versions(repo, tag):
    """The versions.json of a release, {} when there is none."""
    out = gh("release", "download", tag, "--repo", repo, "--pattern", "versions.json", "--output", "-")
    try:
        data = json.loads(out) if out else {}
    except ValueError:
        return {}
    return data if isinstance(data, dict) else {}


def asset_time(repo, tag, name):
    """updated_at of a release asset as "YYYY-MM-DDTHH:MM:SSZ", "" when unknown."""
    out = gh("api", f"repos/{repo}/releases/tags/{tag}")
    try:
        for a in json.loads(out)["assets"]:
            if a["name"] == name and a.get("updated_at"):
                return a["updated_at"]
    except (TypeError, ValueError, KeyError):
        pass
    return ""


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--tag", required=True)
    p.add_argument("--repo", required=True)
    p.add_argument("--cli", default="false")
    p.add_argument("--gui-web", default="false")
    p.add_argument("--cli-from", default="", help="release the CLI files were copied from")
    p.add_argument("--gui-from", default="", help="release the GUI/web files were copied from")
    p.add_argument("--only-built", action="store_true", help="leave out the components not built in this run")
    p.add_argument("--out", default="versions.json")
    args = p.parse_args()

    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    cur = {
        "deew": cargo_version("Cargo.toml"),
        "deew-gui": cargo_version("gui/src-tauri/Cargo.toml"),
        "deew-web": cargo_version("gui/web/Cargo.toml"),
    }
    target = {} if args.only_built else release_versions(args.repo, args.tag)

    versions, built = {}, {}

    def kept(keys, time_key, asset, source_tag, built_now):
        if built_now:
            for k in keys:
                versions[k] = cur[k]
            built[time_key] = now
            return
        if args.only_built:
            return
        if keys[0] in target:
            src, tag = target, args.tag
        elif source_tag:
            src, tag = release_versions(args.repo, source_tag), source_tag
        else:
            src, tag = {}, ""
        for k in keys:
            versions[k] = src.get(k) or cur[k]
        old = src.get("built")
        when = old.get(time_key) if isinstance(old, dict) else ""
        if not when and tag and keys[0] in src:
            when = asset_time(args.repo, tag, asset)
        if when:
            built[time_key] = when

    kept(["deew"], "deew", "deew.exe", args.cli_from, args.cli == "true")
    kept(["deew-gui", "deew-web"], "gui-web", "deew-gui.exe", args.gui_from, args.gui_web == "true")

    ordered = {k: versions[k] for k in ("deew", "deew-gui", "deew-web") if k in versions}
    ordered["built"] = built
    with open(args.out, "w") as f:
        json.dump(ordered, f, indent=2)
        f.write("\n")


if __name__ == "__main__":
    main()
