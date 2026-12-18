#!/usr/bin/env python3
"""Select CI checks and deliveries from the repository's actual dependency boundaries."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys


CHECKS = ("docs", "scripts", "server", "desktop", "server_image")
DELIVERIES = ("server_delivery", "site_delivery", "observability_delivery")
COMPONENTS = CHECKS + DELIVERIES
SERVER = {"server", "desktop", "server_image", "server_delivery"}


def classify(paths):
    """A change to the shared model or wire format must exercise both ends."""
    selected = set()
    for path in paths:
        if path in {"README.md", "README.zh-CN.md", "crates/server/README.md", "dev/check-doc-assets.py", "dev/check-site.mjs"} or path.startswith(("assets/", "human/")):
            selected.add("docs")
        elif path.startswith(("docs/", "site/")) or path == "dev/check-docs-search.mjs":
            selected.update({"docs", "site_delivery"})
        elif path in {"package.json", "bun.lock", "apps/desktop/package.json"}:
            selected.update({"desktop", "docs", "site_delivery"})
        elif path.startswith(".github/ISSUE_TEMPLATE/") or path in {
            "LICENSE", ".github/CODEOWNERS", ".github/copilot-instructions.md",
            ".github/pull_request_template.md", ".github/workflows/pr-template.yml",
            ".github/workflows/pr-template-event.yml", "dev/validate-pr-template.py",
        }:
            continue
        elif path == ".github/workflows/observability-delivery.yml":
            selected.update({"scripts", "observability_delivery"})
        elif path.startswith("deploy/downloads/") or path in {"deploy/Caddyfile", "deploy/site.sh", ".github/workflows/site-delivery.yml"}:
            selected.update({"docs", "scripts", "site_delivery"})
        elif path.startswith(("crates/memory/", "crates/server/", ".cargo/")) or path in {
            "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".dockerignore",
            ".github/workflows/server-delivery.yml",
        }:
            selected.update(SERVER)
            if path in {"crates/server/Dockerfile", ".dockerignore", ".github/workflows/server-delivery.yml"}:
                selected.add("scripts")
        elif path.startswith(("apps/desktop/", "crates/bridge/", "crates/cli/", "crates/clumsiesd/", "packages/clumsies/", ".github/actions/")) or path == ".github/workflows/release.yml":
            selected.add("desktop")
            if path.startswith("crates/clumsiesd/"):
                selected.add("server")
        elif path in {"compose.production.yml", ".env.example"}:
            selected.update(SERVER | {"docs", "scripts", "site_delivery"})
        elif path.startswith("deploy/observability/"):
            selected.add("scripts")
            if not (path.endswith(".md") or Path(path).name.startswith("test") or path.endswith(".test.yml")):
                selected.add("observability_delivery")
        elif path.startswith("deploy/server/"):
            selected.add("scripts")
        elif path in {"dev/ci_impact.py", "dev/test_ci_impact.py"}:
            selected.update(COMPONENTS)
        elif path in {"docker-compose.yml", "justfile"} or path.startswith("dev/"):
            selected.update({"scripts", "server", "desktop"})
        else:
            selected.update(COMPONENTS)
    return {name: name in selected for name in COMPONENTS}


def git(*args):
    return subprocess.check_output(["git", *args], stderr=subprocess.PIPE)


def changed_paths(base, head, *, pull_request=False):
    """Use the entire push or PR range, including both sides of renames and deletions."""
    for sha in (base, head):
        if not re.fullmatch(r"[0-9a-f]{40}", sha) or sha == "0" * 40:
            raise ValueError("A complete commit range is unavailable")
        git("cat-file", "-e", f"{sha}^{{commit}}")
    if pull_request:
        base = git("merge-base", base, head).decode().strip()
    output = git("diff", "--name-only", "--no-renames", "-z", base, head, "--")
    return [os.fsdecode(path) for path in output.split(b"\0") if path]


def event_plan(event_name, event):
    if event_name == "workflow_dispatch":
        return {name: True for name in COMPONENTS}, "Manual full validation"
    try:
        if event_name == "pull_request":
            pr = event["pull_request"]
            paths = changed_paths(pr["base"]["sha"], pr["head"]["sha"], pull_request=True)
        elif event_name == "push":
            paths = changed_paths(event["before"], event["after"])
        else:
            raise ValueError(f"Unsupported event: {event_name}")
    except (KeyError, ValueError, subprocess.CalledProcessError) as error:
        # A missing base must increase coverage, never silently classify the change as docs-only.
        return {name: True for name in COMPONENTS}, f"Full validation: {error}"
    return classify(paths), f"Classified {len(paths)} changed paths"


def gate_errors(needs):
    """Required checks must succeed; only checks absent from the plan may be skipped."""
    if needs.get("changes", {}).get("result") != "success":
        return ["Change detection did not succeed"]
    try:
        plan = json.loads(needs["changes"]["outputs"]["plan"])
        if set(plan) != set(COMPONENTS) or any(type(value) is not bool for value in plan.values()):
            raise ValueError("Invalid component plan")
    except (KeyError, ValueError, TypeError) as error:
        return [f"Missing or invalid component plan: {error}"]
    errors = []
    for name in ("checks", *CHECKS):
        result = needs.get(name, {}).get("result")
        required = name == "checks" or plan[name]
        if result != "success" and (required or result != "skipped"):
            errors.append(f"{name}: {result or 'missing'} (required={required})")
    return errors


def delivery_is_current(component, target, latest):
    """Allow intervening unrelated commits, but never automatically deploy superseded code."""
    if component not in DELIVERIES:
        raise ValueError(f"Not a delivery component: {component}")
    # A force-pushed-away commit cannot be promoted, even if its tree happens to match.
    git("merge-base", "--is-ancestor", target, latest)
    return not classify(changed_paths(target, latest))[component]


def output(name, value):
    line = f"{name}={value}"
    print(line)
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as handle:
            handle.write(line + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("plan", "gate", "current"))
    parser.add_argument("--component", choices=DELIVERIES)
    args = parser.parse_args()
    if args.command == "plan":
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
        plan, reason = event_plan(os.environ["GITHUB_EVENT_NAME"], event)
        print(reason)
        output("plan", json.dumps(plan, separators=(",", ":")))
        for name, selected in plan.items():
            output(name, str(selected).lower())
        if os.environ.get("GITHUB_STEP_SUMMARY"):
            with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as handle:
                handle.write(f"## CI impact\n\n{reason}\n\n| Component | Selected |\n|---|---|\n")
                for name, selected in plan.items():
                    handle.write(f"| {name} | {'yes' if selected else 'no'} |\n")
    elif args.command == "gate":
        errors = gate_errors(json.loads(os.environ["CI_NEEDS"]))
        if errors:
            sys.exit("\n".join(errors))
        print("All required checks passed; unrelated checks were explicitly skipped.")
    else:
        if not args.component:
            parser.error("current requires --component")
        target = os.environ["GITHUB_SHA"]
        git("fetch", "origin", "main")
        latest = git("rev-parse", "origin/main").decode().strip()
        try:
            current = delivery_is_current(args.component, target, latest)
        except subprocess.CalledProcessError:
            # An unavailable history or a non-ancestor target is not permission to deploy.
            current = False
        output("current", str(current).lower())
        if not current:
            print(f"Skip superseded {args.component} at {target}; main is {latest}")


if __name__ == "__main__":
    main()
