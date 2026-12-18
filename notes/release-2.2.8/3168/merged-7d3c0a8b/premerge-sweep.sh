set -e
S=/tmp/claude-0/s/372918094148/scratchpad/3168val
cd $S
mkdir -p bin && cp /home/user/tcl-lsp/target/release/tcl bin/tcl
ls extended.txt >/dev/null
for d in 8.4 8.5 8.6 9.0 9.1; do echo "f3168 $S/bin tcl$d full"; done | xargs -P3 -L1 bash -c 'python3 scripts/run_opt.py $0 $1 $2 $3 40'
for d in 8.6 9.1; do echo "f3168 $S/bin tcl$d aggressive $S/agg.txt"; done | xargs -P2 -L1 bash -c 'python3 scripts/run_opt.py $0 $1 $2 $3 40 $4'
TMPDIR=$S python3 scripts/compare.py full f3168 > $S/cmp-full.out 2>&1
TMPDIR=$S python3 scripts/compare.py aggressive f3168 > $S/cmp-agg.out 2>&1
echo SWEEPDONE
