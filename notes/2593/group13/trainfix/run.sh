#!/usr/bin/env bash
S=/tmp/claude-0/s/176655956270/scratchpad/c2593fix
R=$S/results
cd /home/user/tcl-lsp || exit 1
source scripts/dev/agent-build-env.sh >/dev/null 2>&1
git checkout -q --detach 06c3740b || exit 1
echo "head $(git rev-parse --short HEAD) $(git status --short | wc -l) dirty" | tee $S/summary.txt
cargo build -p tcl-cli --bin tcl -p tcl-lsp-server --bin tcl-lsp-server > $S/build.log 2>&1; echo "build exit $?" | tee -a $S/summary.txt
export TCL_LSP_SERVER_BIN=$PWD/target/debug/tcl-lsp-server TCL_REPORT_TEST_CLI=$PWD/target/debug/tcl
rm -rf $R; mkdir -p $R/partition-1 $R/partition-2 $R/partition-3 $R/multi-folder
for p in 1 2 3; do
  rm -f editors/vscode/.vscode-test/mocha-result.json
  TCL_LSP_TEST_PARTITION=$p/3 make test-ext-partition > $S/ext-$p.log 2>&1; rc=$?
  cp editors/vscode/.vscode-test/mocha-result.json $R/partition-$p/ 2>/dev/null
  echo "partition $p exit $rc: $(grep -E '^\s+[0-9]+ (passing|failing|pending)' $S/ext-$p.log | tr -s ' ' | tr '\n' ' ')" | tee -a $S/summary.txt
done
rm -f editors/vscode/.vscode-test/mocha-result-multifolder.json
make test-ext-multi-folder > $S/ext-multi.log 2>&1; rc=$?
cp editors/vscode/.vscode-test/mocha-result-multifolder.json $R/multi-folder/ 2>/dev/null
echo "multi-folder exit $rc: $(grep -E '^\s+[0-9]+ (passing|failing|pending)' $S/ext-multi.log | tr -s ' ' | tr '\n' ' ')" | tee -a $S/summary.txt
git status --short | tee -a $S/summary.txt
node scripts/dev/verify-vscode-test-results.mjs "$PWD" "$R" > $S/verify-before.txt 2>&1; echo "verify-results on head exit $?: $(tail -1 $S/verify-before.txt | cut -c1-200)" | tee -a $S/summary.txt
bash scripts/dev/test-vscode-test-partitions.sh > $S/partitions-before.txt 2>&1; echo "test-vscode-test-partitions on head exit $?" | tee -a $S/summary.txt
git apply $S/fix.patch || { echo "apply failed" | tee -a $S/summary.txt; exit 1; }
node scripts/dev/verify-vscode-test-results.mjs "$PWD" "$R" > $S/verify-after.txt 2>&1; echo "verify-results with fix exit $?: $(tail -1 $S/verify-after.txt | cut -c1-300)" | tee -a $S/summary.txt
bash scripts/dev/test-vscode-test-partitions.sh > $S/partitions-after.txt 2>&1; echo "test-vscode-test-partitions with fix exit $?: $(tail -1 $S/partitions-after.txt | cut -c1-200)" | tee -a $S/summary.txt
node -e 'const fs=require("fs");const p="editors/vscode/test-partitions.json";const m=JSON.parse(fs.readFileSync(p));m.partitions["3"]=m.partitions["3"].filter(f=>f!=="commands.test.js");m.partitions["2"].push("commands.test.js");fs.writeFileSync(p,JSON.stringify(m,null,2)+"\n")'
node scripts/dev/verify-vscode-test-partitions.mjs "$PWD" > $S/rebalance.txt 2>&1; echo "moving commands.test.js to partition 2 -> verify-partitions exit $?: $(grep -o 'Error: .*' $S/rebalance.txt | head -1)" | tee -a $S/summary.txt
git checkout -q -- . && git status --short | tee -a $S/summary.txt
echo "== DONE 2593fix" | tee -a $S/summary.txt
