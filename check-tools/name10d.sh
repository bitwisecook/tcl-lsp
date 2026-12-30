# ordinary renames on 10's rename head; arguments: TAG OUTDIR
T=${1:-p10d}; O=/home/user/out/${2:-check-81f88344}; mkdir -p $O; until grep -q "$T .*built\|FAILED" /tmp/log/build-$T.out; do sleep 2; done
S=/home/user/bin/tcl-lsp-server-$T; cd /mnt/project-files/release-2.2.8/wname
r(){ l=$1; shift; env "$@" J=2 python3 gen.py $S $V > $O/wname-$l.txt 2>&1; echo "== $l $(grep TOTAL $O/wname-$l.txt)"; }
V=8.6 r each-8.6 EACH=1 & V=9.0,9.1 r each-9 EACH=1 NINE=1 & wait
for i in 1 2 3; do V=8.6 r r8$i SEED=80$i N=120 & V=9.0,9.1 r r9$i SEED=90$i N=80 & wait; done
V=8.6 r test SEED=811 N=80 KIND=test,proc & V=8.6 r ns SEED=812 N=100 KIND=ns,var & wait
echo NAMEDONE
