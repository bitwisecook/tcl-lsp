# 14's rename head 33d8652948 (p10h): small14, 14's sets, then random programs with new seeds, against v2.2.7
until grep -q "p10h .*built\|FAILED" /tmp/log/build-p10h.out; do sleep 1; done; grep -q FAILED /tmp/log/build-p10h.out && exit 1
O=/home/user/out/check-33d86529; mkdir -p $O; S=/home/user/bin/tcl-lsp-server-p10h; V2=/home/user/bin/tcl-lsp-server-v227; G=/mnt/project-files/release-2.2.8/wname; X=/mnt/project-files/chunk-14/oo-rename/second-round
r(){ l=$1; v=$2; shift 2; (cd $G; env "$@" J=1 python3 gen.py $S $v > $O/$l.txt 2>&1); echo "== $l $(grep TOTAL $O/$l.txt)"; }
(cd $G; python3 small14.py $S 8.6 > $O/small14-8.6.txt 2>&1; echo "== small14 $(grep TOTAL $O/small14-8.6.txt)"; python3 small14.py $S 9.0 > $O/small14-9.txt 2>&1; echo "== small14 9 $(grep TOTAL $O/small14-9.txt)")
(r r821 8.6 SEED=821 N=100; r r822 8.6 SEED=822 N=100; r ns831 8.6 SEED=831 N=100 KIND=ns,var; echo L1) &
(r r921 9.0 SEED=921 N=100; r r922 9.0 SEED=922 N=100; r ns931 9.0 SEED=931 N=100 KIND=ns,var; echo L2) &
(r r823 8.6 SEED=823 N=100; r pr832 8.6 SEED=832 N=100 KIND=proc; r test833 8.6 SEED=833 N=80 KIND=test,proc; echo L3) &
(cd $X; for x in beside own shared nsgen; do J=1 python3 $x.py $S 8.6 > $O/x-$x.txt 2>&1; echo "== $x $(grep TOTAL $O/x-$x.txt)"; done; echo L4) & wait; echo N14DONE
