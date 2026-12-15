"""Check sampled commands against the names in their Tk release manuals."""

import argparse
import json
from pathlib import Path
import re
import subprocess


RELEASE_PROFILES = {
    "tk8.4.20": "tcl8.4",
    "tk8.5.19": "tcl8.5",
    "tk8.6.18": "tcl8.6",
    "tk9.0.4": "tcl9.0",
    "tk9.1.0": "tcl9.1",
}
MANUALS = {
    "tk": "tk",
    "ttk_button": "ttk::button",
    "ttk_entry": "ttk::entry",
    "ttk_notebook": "ttk::notebook",
    "ttk_treeview": "ttk::treeview",
    "ttk_toggleswitch": "ttk::toggleswitch",
}


def manual_names(path, command):
    source = path.read_text()
    detector = (
        r"\\fBtk ([a-z][a-z0-9]*)" if command == "tk"
        else r"\\fIpath[Nn]ame(?:\\fR)?\s+\\fB([a-z][a-z0-9]*)"
    )
    methods = set(re.findall(detector, source, re.IGNORECASE))
    options = set()
    for line in source.splitlines():
        if line.startswith(r".\" METHOD: "):
            methods.add(line.split("METHOD:", 1)[1].strip())
        if line.startswith(r".OP \-"):
            options.add(line.split()[1].replace(r"\-", "-"))
    return methods, options


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--source-root", required=True, type=Path)
    args = parser.parse_args()
    rows = []
    for release, profile in RELEASE_PROFILES.items():
        data = json.loads(subprocess.check_output(
            [args.cli.resolve(), "registry-dump", "--dialect", profile, "--json"], text=True
        ))
        catalogue = {command["name"]: command for command in data["commands"]}
        for manual, command in MANUALS.items():
            path = args.source_root / release / "doc" / f"{manual}.n"
            if not path.is_file():
                continue
            methods, options = manual_names(path, command)
            registered = catalogue[command]
            subcommands = registered["subcommands"]
            missing_methods = methods - {item["name"] for item in subcommands}
            option_names = set(registered["switches"])
            for item in subcommands:
                option_names.update(item["options"])
            missing_options = options - option_names
            if missing_methods or missing_options:
                parser.exit(
                    1, f"{release} {command}: missing methods {sorted(missing_methods)}, "
                    f"missing options {sorted(missing_options)}\n"
                )
            rows.append((len(methods), len(options)))
    if len(rows) != 22:
        parser.exit(1, f"Expected 22 manual and release pairs, checked {len(rows)}\n")
    print(
        f"{len(rows)} release rows, {sum(methods for methods, _ in rows)} method names, "
        f"{sum(options for _, options in rows)} option names matched"
    )


if __name__ == "__main__":
    main()
