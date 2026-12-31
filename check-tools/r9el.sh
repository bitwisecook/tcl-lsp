O=/home/user/out/check-9with8; cd /tmp; R=/home/user/scripts/rawc.py
S=/tmp/steward/run/files-src; W=/tmp/steward/run/files-wide
w(){ until grep -q "^$1 .* built\|$1 BUILD FAILED" /tmp/log/clean.out; do sleep 3; done; }
until grep -q R9EJDONE /tmp/log/r9ej.log; do sleep 2; done
FILES=$S python3 $R $O p3rs; FILES=$W SUF=-wide python3 $R $O p3rs
w p9ek
FILES=$S python3 $R $O p9ek p3rs > $O/raw-src.txt 2>&1; echo "== ek src exit $?"; grep '^==' $O/raw-src.txt
FILES=$W SUF=-wide python3 $R $O p9ek p3rs > $O/raw-wide.txt 2>&1; echo "== ek wide exit $?"; grep '^==' $O/raw-wide.txt
echo EKDONE
FILES=$S python3 $R $O p9ek p9ej > $O/raw-src-inc.txt 2>&1; echo "== inc src exit $?"; grep '^==' $O/raw-src-inc.txt
w p10k
for x in "$S " "$W -wide"; do set -- $x; FILES=$1 SUF=$2 python3 $R $O p10k p10j p9ek > $O/raw-10$2.txt 2>&1; echo "== 10$2 exit $?"; grep '^==' $O/raw-10$2.txt; done
echo R9ELDONE
