set -u
S=/tmp/claude-0/s/372918094148/scratchpad
V=$S/3168val
cd /home/user/tcl-lsp
git fetch -q origin rust && git checkout -q --detach c994f2ebc92083433032589f2f9d582ff2f310c3
echo "HEAD $(git rev-parse --short HEAD)"
rm -rf target/release target/debug/incremental
source scripts/dev/agent-build-env.sh >/dev/null 2>&1
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/user/tcl-lsp/target
(cd rust && cargo build -q --release -p tcl-cli > $S/3184-pm-build.log 2>&1); echo "build EXIT $?"
mkdir -p $V/binm && cp target/release/tcl $V/binm/tcl
cd $V && rm -rf results/opt/m3184 results/cmp-*.json
for d in 8.4 8.5 8.6 9.0 9.1; do echo "m3184 $V/binm tcl$d full"; done | xargs -P3 -L1 bash -c 'python3 scripts/run_opt.py $0 $1 $2 $3 40' > /dev/null
for d in 8.6 9.1; do echo "m3184 $V/binm tcl$d aggressive $V/agg.txt"; done | xargs -P2 -L1 bash -c 'python3 scripts/run_opt.py $0 $1 $2 $3 40 $4' > /dev/null
TMPDIR=$V python3 scripts/compare.py full m3184 2>&1 | tail -1
TMPDIR=$V python3 scripts/compare.py aggressive m3184 2>&1 | tail -1
python3 - <<'PY'
import json
R='/tmp/claude-0/s/372918094148/scratchpad/3168val/results/'
for p in ['full','aggressive']:
    d=json.load(open(R+f'cmp-{p}.json'))['m3184']
    bad=sorted({k2 for k,v in d.items() for k2,v2 in v.items() if 'MISMATCH' in json.dumps(v2)})
    print(p,'mismatch fixtures:',bad)
PY
rm -rf $S/3184pm
bash $S/3001/replay.sh $V/binm $S/3184pm $S/3001/fx/*.tcl $S/3001/fx2/*.tcl > $S/3184pm.txt 2>&1
n=0; for w in $S/3184pm/*/; do (cd $w; for v in orig opt; do sed -E 's/line [0-9]+/line N/g; s/(orig|opt)(\.res)?\.tcl/F.tcl/g' $v.err > $v.errn; sed -E 's/line [0-9]+/line N/g; s/(orig|opt)(\.res)?\.tcl/F.tcl/g' $v.res > $v.resn; done; cmp -s orig.out opt.out && cmp -s orig.errn opt.errn && cmp -s orig.rc opt.rc && cmp -s orig.resn opt.resn) || n=$((n+1)); done
echo "replay cells=$(ls -d $S/3184pm/*/ | wc -l) real-diff=$n c52-fold=$(grep -l 'return 1}' $S/3184pm/c52-ns-*/opt.tcl | wc -l)/25"
R=/home/user/audit/notes/release-2.2.8/validation/chunk-03-3001/repro
for f in p1_dynamic_link p2_oo_method_link p3_ensemble_link; do for d in 8.4 8.5 8.6 9.0 9.1; do $V/binm/tcl opt --dialect tcl$d --profile full $R/$f.tcl 2>/dev/null | grep -v '^#' > $S/pm_o.tcl; printf '%s %s orig=%s opt=%s\n' $f $d "$(tclsh$d $R/$f.tcl 2>&1|head -1)" "$(tclsh$d $S/pm_o.tcl 2>&1|head -1)"; done; done
cd /home/user/tcl-lsp/rust && cargo test -q -p tcl-cli --test value_transfers_cli_opt -- opt_keeps_a_local_a_computed opt_keeps_a_local_that_an_unresolved opt_folds_a_local_that_a_namespace 2>&1 | grep "test result"
df -h /home/user | tail -1
echo PMDONE
