#!/bin/bash
# vscode-tests.sh CHECKOUT [PART...]: CI's VS Code tests with the debug build of CHECKOUT.
# Parts: 1 2 3 multi lint; all by default. Logs: /tmp/vscode-tests/.
set -u
R=$(realpath "$1"); shift; [ $# -eq 0 ] && set -- lint 1 2 3 multi
cd "$R" || exit 2; L=/tmp/vscode-tests; mkdir -p $L; bad=0
B=${CARGO_TARGET_DIR:-$R/target}/debug
[ -x "$B/tcl-lsp-server" ] && [ -x "$B/tcl" ] || { echo "first: cargo build -p tcl-lsp-server -p tcl-cli --bins"; exit 2; }
M=rust/tcl-cli/gui/mermaid.min.js; V=$(sed -n 's/^MERMAID_VERSION *:= *//p' Makefile)
if [ ! -f $M ]; then # the CDN in the Makefile is blocked here; npm has the same file
    D=$(mktemp -d); (cd "$D" && npm pack --silent "mermaid@$V" >/dev/null && tar xzf mermaid-*.tgz package/dist/mermaid.min.js)
    cp "$D/package/dist/mermaid.min.js" $M && touch $M; rm -r "$D"
fi
export TCL_LSP_SERVER_BIN=$B/tcl-lsp-server TCL_REPORT_TEST_CLI=$B/tcl
for p in "$@"; do
    case $p in
    lint) (make check-vscode-test-partitions && cd editors/vscode && npm run lint) > $L/$p.log 2>&1;;
    multi) timeout 900 make test-ext-multi-folder > $L/$p.log 2>&1;;
    *) TCL_LSP_TEST_PARTITION=$p/3 timeout 900 make test-ext-partition > $L/$p.log 2>&1;;
    esac
    r=$?; [ $r -eq 0 ] || bad=1
    echo "part $p: exit $r $(sed 's/\x1b\[[0-9;]*m//g' $L/$p.log | grep -E '^ *[0-9]+ (passing|failing|pending)' | tr -s ' ' | tr '\n' ' ')"
    [ $r -eq 0 ] || sed 's/\x1b\[[0-9;]*m//g' $L/$p.log | awk '/^ *[0-9]+ failing/{p=1} p{print} /test\(s\) failed/&&p{exit}' | head -80
done
exit $bad
