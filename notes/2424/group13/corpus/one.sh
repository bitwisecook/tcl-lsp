#!/usr/bin/env bash
# one.sh BIN OUTDIR FILE — diag --json and opt --profile full for one corpus file.
bin=$1 out=$2 f=$3
key=$(printf '%s' "$f" | sed 's#^/home/user/tcl-lsp/tmp/##; s#/#__#g')
timeout 120 "$bin" diag --json "$f" > "$out/diag/$key.json" 2> "$out/diag/$key.err"; echo "$? $key" >> "$out/diag.rc"
timeout 120 "$bin" opt --profile full "$f" > "$out/opt/$key.tcl" 2> "$out/opt/$key.err"; echo "$? $key" >> "$out/opt.rc"
