import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import itertools
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument("output", type=Path, help="directory for replay results")
parser.add_argument("--rewrites", action="store_true")
options = parser.parse_args()
receipt = Path(__file__).resolve().parent
probe = Path(".claude/skills/tcl-probe/tcl_probe.py").resolve()
products = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "debug"
fixture_root = receipt.parent
fixture_names = sorted({row["fixture"] for row in json.loads(
    (receipt / "candidate.json").read_text()
)})
paths = {
    name: (receipt / Path(name).name if name.startswith(("chunk05-controls/", "repros/exact-line-"))
           else fixture_root / name)
    for name in fixture_names
}
releases = ("8.4", "8.5", "8.6", "9.0", "9.1")
reference = Path(os.environ["TCL_LSP_TCL_BIN_DIR"])
output = options.output.resolve()

spec = importlib.util.spec_from_file_location("tcl_probe", probe)
harness = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = harness
spec.loader.exec_module(harness)

def run(args, cwd=None, script=None):
    return subprocess.run(
        args, cwd=cwd, input=script, capture_output=True, text=True, timeout=100,
    )

def outcome(process):
    return dict(exit=process.returncode, stdout=process.stdout, stderr=process.stderr)

def ref(path, release, completion=False):
    executable = reference / f"tclsh{release}"
    if completion:
        invocation = (f"set code [catch {{source {{{path.name}}}}} value]\n"
                      'puts [list $code $value]\n')
        return outcome(run([executable], path.parent, invocation))
    return outcome(run([executable, path.name], path.parent))

def capture_json(args):
    result = run([sys.executable, probe, *args])
    if result.returncode:
        raise RuntimeError(f"{args}: {result.stderr}\n{result.stdout}")
    return json.loads(result.stdout)

def pos(entries, suffix):
    return [{key: entry.get(key) for key in (f"line{suffix}", f"col{suffix}", "suppressed")}
            for entry in entries if entry["code"] == "W140"]

def verify_release(release):
    rows = [dict(fixture=name, release=release, native=ref(path, release))
            for name, path in paths.items()]
    cli = capture_json(["diag", *paths.values(), "--tcl-bin", products / "tcl", "--dialect",
                        f"tcl{release}", "--show-suppressed", "--require-fresh", "--json"])
    cli_by_path = {path: [] for path in paths.values()}
    for entry in cli["diagnostics"]:
        cli_by_path[Path(entry["file"]).resolve()].append(entry)
    binary = products / "tcl-lsp-server"
    harness.check_fresh([harness.binary_info(binary, harness.newest_source())], True)
    isolated = output / "lsp" / release
    isolated.mkdir(parents=True, exist_ok=True)
    with harness.LspSession(isolated, binary) as session:
        for path, row in zip(paths.values(), rows, strict=True):
            uri = session.open(path, f"tcl{release}")
            lsp = harness.op_diagnostics(session, uri, settle=True)
            row.update(cli=pos(cli_by_path[path], 1), lsp=pos(lsp["diagnostics"], 0))
            session.client.send_notification("textDocument/didClose", {"textDocument": {"uri": uri}})
            session.texts.pop(uri)
    return rows

def rewrite(pair):
    name, profile = pair
    path = paths[name]
    rewritten = output / "rewritten" / profile / name
    rewritten.parent.mkdir(parents=True, exist_ok=True)
    opt = run([products / "tcl", "opt", "--dialect", f"tcl{profile}", path])
    if opt.returncode:
        raise RuntimeError(f"tcl opt {path} Tcl {profile}: {opt.stderr}")
    rewritten.write_text(opt.stdout)
    rows = []
    for release in releases:
        original = [ref(path, release), ref(path, release, completion=True)]
        changed = [ref(rewritten, release), ref(rewritten, release, completion=True)]
        rows.append(dict(fixture=name, profile=profile,
                         release=release, matches=original == changed,
                         results=[original, changed]))
    return rows

output.mkdir(parents=True, exist_ok=True)
with ThreadPoolExecutor(max_workers=4) as workers:
    rows = list(itertools.chain.from_iterable(workers.map(verify_release, releases)))
    (output / "comparisons.json").write_text(json.dumps(rows, indent=2) + "\n")
    print(f"{len(rows)} comparisons")
    if options.rewrites:
        rewrite_paths = [name for name in paths if Path(name).parts[0] in
                         {"target-order", "chunk05-controls"}]
        rewritten = list(itertools.chain.from_iterable(
            workers.map(rewrite, itertools.product(rewrite_paths, releases))))
        (output / "rewrites.json").write_text(json.dumps(rewritten, indent=2) + "\n")
        print(f"{sum(row['matches'] for row in rewritten)}/{len(rewritten)} rewrites match")
hashes = []
for product in (products / "tcl", products / "tcl-lsp-server"):
    with product.open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    hashes.append(f"{digest}  {product.name}")
(output / "binaries.sha256").write_text("\n".join(hashes) + "\n")
