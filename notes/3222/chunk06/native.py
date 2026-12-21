import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).parent
PINS = dict(zip(("8.4", "8.5", "8.6", "9.0", "9.1"),
                ("8.4.20", "8.5.19", "8.6.18", "9.0.5", "9.1.0")))
CASES = {
    "max_plus_one": ("9223372036854775807", "1"),
    "min_minus_one": ("-9223372036854775808", "-1"),
    "max_minus_one": ("9223372036854775807", "-1"),
    "min_plus_one": ("-9223372036854775808", "1"),
    "ordinary": ("40", "2"),
}

def run(argv, *, stdin=None):
    p = subprocess.run(argv, input=stdin, capture_output=True, text=True,
                       env={**os.environ, "LC_ALL": "C.UTF-8"}, timeout=10)
    return dict(exit=p.returncode, stdout=p.stdout, stderr=p.stderr)

rows = []
with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
    source = Path(tmp) / "repro.tcl"
    driver = Path(tmp) / "source-result.tcl"
    driver.write_text("set code [catch {source [lindex $argv 0]} result]\nputs [list SOURCE_RESULT $code $result]\nexit $code\n")
    for release, expected in PINS.items():
        tclsh = f"/workspace/scratch/chunk06-tcl-bin/tclsh{release}"
        assert run([tclsh], stdin="puts [info patchlevel]\n") == dict(exit=0, stdout=f"{expected}\n", stderr="")
        for case, (initial, amount) in CASES.items():
            for slot in ["n", "a(n)"]:
                observed = {}
                for form in ["variable", "literal"]:
                    operand = "$d" if form == "variable" else amount
                    source.write_text(f'proc p {{}} {{\n    set {slot} {initial}\n    set d {amount}\n    return [incr {slot} {operand}]\n}}\nputs "value=[p]"\n')
                    observed[form] = { "file": run([tclsh, str(source)]),
                                       "source": run([tclsh, str(driver), str(source)]) }
                rows.append(dict(tcl=expected, case=case, slot=slot, **observed))
(ROOT / "native.json").write_text(json.dumps(rows, indent=2) + "\n")
for row in rows:
    if row["variable"] != row["literal"]:
        print(row["tcl"], row["slot"], row["case"],
              row["variable"]["file"]["stdout"].strip(), "vs",
              row["literal"]["file"]["stdout"].strip())
print(len(rows), "paired native rows")
