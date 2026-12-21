"""Compare the C24 command in the Tcl 8.5 and Tcl 8.6 procedure bodies."""

import os
from pathlib import Path
import re
import subprocess
import sys


def invocation(disassembly, terminator):
    literals = ['"array"', '"for"', '"k v"', '"a"', '" lappend out $v "']
    if terminator == "invokeReplace 5 1":
        literals.append('"::array"')
    instructions = []
    for line in disassembly.splitlines():
        match = re.match(r"^\s*\(\d+\)\s+([^#]+?)(?:\s+#\s*(.*))?$", line)
        if match is None:
            continue
        opcode, comment = match.groups()
        opcode = opcode.strip()
        if re.fullmatch(r"push1 \d+", opcode):
            instructions.append(f"push1 {comment}")
            continue
        if opcode == terminator:
            expected = [f"push1 {value}" for value in literals]
            if instructions[-len(expected):] == expected:
                return expected + [opcode]
        instructions.clear()
    raise AssertionError(f"No array for sequence ending in {terminator}\n{disassembly}")


source = Path(sys.argv[1]).resolve()
receipt = Path(sys.argv[2])
binary = Path(os.environ["CARGO_TARGET_DIR"]) / "debug/tcl"
for version, terminator in (("8.5", "invokeStk1 5"), ("8.6", "invokeReplace 5 1")):
    script = "catch {source [lindex $argv 0]}\nputs [tcl::unsupported::disassemble proc run]\n"
    driver = receipt / "array-for-disassemble.tcl"
    driver.write_text(script)
    native = subprocess.check_output([f"tclsh{version}", driver, source], text=True)
    product = subprocess.check_output([binary, "dis", "--dialect", f"tcl{version}", source], text=True)
    (receipt / f"array-for-native-{version}.txt").write_text(native)
    (receipt / f"array-for-cli-{version}.txt").write_text(product)
    native_body = native.split('Command 2: "array for ', 1)[1].split("  Command 3:", 1)[0]
    product_body = product.split("ByteCode ::run,", 1)[1]
    layout = invocation(native_body, terminator)
    assert layout == invocation(product_body, terminator)
    print(f"Tcl {version} native and CLI match all {len(layout)} array for instructions")
    print("\n".join(f"  {instruction}" for instruction in layout))
