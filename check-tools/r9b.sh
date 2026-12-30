# chunk 02's repair 70d2c378ac (p9b) against 9's c8177fe965 (p9) and 7's (p7h)
until grep -q "p9b .*built\|p9b BUILD" /tmp/log/build-p9b.out; do sleep 2; done; grep -q FAILED /tmp/log/build-p9b.out && exit 1
N=p9b; R=p9; D=check-70d2c378; O=/home/user/out/$D; mkdir -p $O; J_=/home/user/scripts/j.sh; export PATH=/tmp/steward/bin:$PATH; ln -sf /home/user/bin/tcl-$N /tmp/steward/bin/tcl-$N; B=/home/user/bin/tcl
a(){ $J_ $D wcatch-8.6 wcatch python3 p.py 8.6 $N $R p7h; $J_ $D wnest-8.6 wnest python3 p.py 8.6 $N $R p7h; $J_ $D w2290 w2290 python3 p.py 8.6 $N $R; echo ADONE; }
b(){ cd /tmp/steward/run/wdyn; for s in 1 2 3 4 5; do SEED=90$s N=300 TST=1 J=1 python3 p.py 8.6 $N p7h > $O/wdyn-tst-$s.txt 2>&1; SEED=91$s N=300 J=1 python3 p.py 8.6 $N p7h > $O/wdyn-$s.txt 2>&1; echo "$s $(grep -h LOST $O/wdyn-tst-$s.txt | head -1) || $(grep -h LOST $O/wdyn-$s.txt | head -1)"; done; echo BDONE; }
c(){ mkdir -p /tmp/r/w213; cd /tmp/r/w213; python3 /mnt/project-files/chunk-04/w213/gen.py $B-$N $B-$R $B-p7h $B-v227 > $O/w213.txt 2>&1; echo CDONE
J=1 python3 /home/user/scripts/allc.py $N $R > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=1 python3 /home/user/scripts/allc.py $N $R > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt | cut -c1-500; echo TDONE; }
a & b & c & wait; echo R9BDONE
