#!/usr/bin/env bash
# usage: run2243.sh red|green
set -u
phase=$1
cd /home/user/tcl-lsp/rust
source ../scripts/dev/agent-build-env.sh >/dev/null
log=/home/user/tracker/notes/2243/$phase.log
: > $log
echo "== $phase on $(git rev-parse --short HEAD) $(git status --short | tr '\n' ' ')" | tee -a $log
cargo test -p tcl-lsp-db --test compiler_check_corpus compiler_check_memo_reads_taints_with_their_own_unit > /tmp/$phase-2243-db.log 2>&1; echo "lsp-db test exit $?" | tee -a $log
grep -E "^test |panicked|test result" /tmp/$phase-2243-db.log | cut -c1-300 | head -5 | tee -a $log
cargo test -p tcl-lsp-server --test e2e startup_argc_stays_clean_beside_tainted_argv_words > /tmp/$phase-2243-e2e.log 2>&1; echo "e2e test exit $?" | tee -a $log
grep -E "^test |panicked|test result" /tmp/$phase-2243-e2e.log | cut -c1-300 | head -5 | tee -a $log
cargo build -q -p tcl-lsp-server -p tcl-cli 2>&1 | tail -3
cd /home/user/tcl-lsp
f=/home/user/tcl-lsp/tmp/tcllib-2.0/modules/imap4/imap4.tcl
python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed $f 2>&1 | grep -E "^binary|T100|DIAGNOSTICS|imap4.tcl  " | grep -E "binary|T100|RUN_EXIT|tcl +[a-z]" | tail -6 | tee -a $log
for i in 1 2 3 4 5 6; do
  out=$(python3 .claude/skills/tcl-probe/tcl_probe.py lsp --require-fresh --settle diagnostics $f 2>&1)
  [ $i -eq 1 ] && echo "$out" | grep -E "^server" | tee -a $log
  echo "lsp run $i: $(echo "$out" | grep -c ' T100 ') T100; $(echo "$out" | grep ' T100 ' | awk '{print $2}' | tr '\n' ' ')" | tee -a $log
done
echo "RUN DONE"
