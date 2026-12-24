"""replay.py TCL TCLSH_DIR [SET]: compare each program with its `tcl opt` rewrite.

SET is `filed` (programs/), `colons` (#3160), `globals.json` or `loops.json`.
"""
import itertools
import json
import pathlib
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).parent
SERIES = "8.4 8.5 8.6 9.0 9.1".split()


def colons():
    names = {
        "rel": ["a::b", "a:::b", "a::::b"],
        "abs": ["::a::b", "::a:::b", ":::a::b", "a:::b", "a::b"],
        "glob": ["::g", ":::g", "::::g"],
        "elem": ["a::h(k)", "a:::h(k)", "::a::h(k)"],
    }
    reads = [
        "puts ${%s}", "puts $%s", "puts [set %s]", 'if 1 "puts \\$%s"',
        "puts [expr {$%s + 1}]", "puts [incr %s]", "puts [append %s z]", "puts [catch {set %s}]",
    ]
    out = {}
    for kind, group in names.items():
        for write, read in itertools.product(group, group):
            if write == read and ":::" not in write:
                continue
            for shape in reads:
                body = (f"set {write} 3; set {read} 4; {shape % read}; set {write} 5; "
                        f"puts [set {read}]; unset {write}; puts [info exists {read}]")
                key = f"{kind} {write} {read} {shape}"
                out[key + " top"] = "namespace eval a {}\n" + body.replace("; ", "\n") + "\n"
                out[key + " proc"] = f"namespace eval a {{}}\nproc p {{}} {{{body}}}\np\n"
    return out


def programs(name):
    if name == "filed":
        return {p.stem: p.read_text() for p in sorted((HERE / "programs").glob("*.tcl"))}
    return colons() if name == "colons" else json.loads((HERE / name).read_text())


def output(tclsh, text):
    run = subprocess.run([tclsh], input=text, capture_output=True, text=True, timeout=30)
    return run.stdout, run.stderr.split("\n")[0]


def main():
    tcl, pins = sys.argv[1:3]
    chosen = programs(sys.argv[3] if len(sys.argv) > 3 else "filed")

    def check(job):
        series, (name, text) = job
        with tempfile.NamedTemporaryFile("w", suffix=".tcl") as file:
            file.write(text)
            file.flush()
            rewrite = subprocess.run(
                [tcl, "opt", "--profile", "full", "--dialect", "tcl" + series, file.name],
                capture_output=True, text=True,
            ).stdout
        tclsh = f"{pins}/tclsh{series}"
        return series, name, output(tclsh, text) == output(tclsh, rewrite)

    with ThreadPoolExecutor(4) as pool:
        results = list(pool.map(check, itertools.product(SERIES, chosen.items())))
    wrong = [r for r in results if not r[2]]
    for series, name, _ in wrong:
        print("wrong", series, name)
    print(len(results), "runs", len(wrong), "wrong")


if __name__ == "__main__":
    main()
