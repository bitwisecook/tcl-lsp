"""Run a Tcl script through the WASM product: `tcl compwasm` + the real runtime under wasmtime.

usage: wasm_run.py TCL_BIN RUNTIME_WASM SCRIPT RELEASE OUT_PREFIX
Writes OUT_PREFIX.stdout (script output, then '--- code N', the result and the
options dictionary), .stderr and .status.
"""
import subprocess
import sys
import tempfile
from pathlib import Path


def void_bootstrap(profile: str) -> str:
    return f"""(module
  (import "tcl" "memory" (memory 1))
  (import "tcl" "tcl_runtime_create_interp" (func $create (result i32)))
  (import "tcl" "tcl_runtime_set_current_interp" (func $setcur (param i32)))
  (import "tcl" "tcl_engine_set_release" (func $release (param i32 i32 i32) (result i32)))
  (import "user" "::top" (func $top))
  (export "memory" (memory 0))
  (func (export "_start")
    (local $interp i32)
    (local.set $interp (call $create))
    (call $setcur (local.get $interp))
    (if (i32.ne (call $release (local.get $interp) (i32.const 0x180000) (i32.const {len(profile)})) (i32.const 0)) (then unreachable))
    (call $top))
  (data (i32.const 0x180000) "{profile}"))
"""


def bootstrap(profile: str) -> str:
    return f"""(module
  (import "tcl" "memory" (memory 1))
  (import "tcl" "tcl_runtime_create_interp" (func $create (result i32)))
  (import "tcl" "tcl_runtime_set_current_interp" (func $setcur (param i32)))
  (import "tcl" "tcl_engine_set_release" (func $release (param i32 i32 i32) (result i32)))
  (import "tcl" "Tcl_GetStringFromObj" (func $getstr (param i32 i32) (result i32)))
  (import "user" "::top" (func $top (result i32 i32 i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (export "memory" (memory 0))
  (func $write (param $ptr i32) (param $len i32)
    (i32.store (i32.const 0x190008) (local.get $ptr))
    (i32.store (i32.const 0x19000C) (local.get $len))
    (drop (call $fd_write (i32.const 1) (i32.const 0x190008) (i32.const 1) (i32.const 0x190010))))
  (func $obj (param $o i32)
    (local $p i32)
    (local.set $p (call $getstr (local.get $o) (i32.const 0x190000)))
    (call $write (local.get $p) (i32.load (i32.const 0x190000))))
  (func (export "_start")
    (local $interp i32) (local $code i32) (local $result i32) (local $options i32)
    (local.set $interp (call $create))
    (call $setcur (local.get $interp))
    (if (i32.ne (call $release (local.get $interp) (i32.const 0x180000) (i32.const {len(profile)})) (i32.const 0)) (then unreachable))
    (call $top)
    (local.set $options)
    (local.set $result)
    (local.set $code)
    (call $write (i32.const 0x180100) (i32.const 9))
    (i32.store8 (i32.const 0x180200) (i32.add (i32.const 48) (local.get $code)))
    (call $write (i32.const 0x180200) (i32.const 1))
    (call $write (i32.const 0x180110) (i32.const 1))
    (call $obj (local.get $result))
    (call $write (i32.const 0x180120) (i32.const 13))
    (call $obj (local.get $options))
    (call $write (i32.const 0x180110) (i32.const 1)))
  (data (i32.const 0x180000) "{profile}")
  (data (i32.const 0x180100) "--- code ")
  (data (i32.const 0x180110) "\\n")
  (data (i32.const 0x180120) "\\n--- options\\n"))
"""


def main() -> None:
    tcl, runtime, script, release, prefix = sys.argv[1:6]
    with tempfile.TemporaryDirectory() as tmp:
        module = Path(tmp, "module.wasm")
        comp = subprocess.run([tcl, "compwasm", "--dialect", f"tcl{release}", script, "-o", str(module)],
                              capture_output=True)
        if comp.returncode:
            Path(prefix + ".stdout").write_bytes(b"")
            Path(prefix + ".stderr").write_bytes(b"compwasm failed:\n" + comp.stderr)
            Path(prefix + ".status").write_text("compile-failed\n")
            return
        boot = Path(tmp, "boot.wat")
        void = b"codegen plan: general" in comp.stderr
        boot.write_text((void_bootstrap if void else bootstrap)(f"tcl{release}"))
        Path(prefix + ".plan").write_text("void\n" if void else "result\n")
        run = subprocess.run(["wasmtime", "run", "--dir", ".", "--preload", f"tcl={runtime}",
                              "--preload", f"user={module}", str(boot)],
                             capture_output=True, stdin=subprocess.DEVNULL)
        Path(prefix + ".stdout").write_bytes(run.stdout)
        Path(prefix + ".stderr").write_bytes(run.stderr)
        Path(prefix + ".status").write_text(f"{run.returncode}\n")


if __name__ == "__main__":
    main()
