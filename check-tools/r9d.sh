# 9 with chunk 02's list repair 0b08274bca (p9d) against b2d80a1bbd's behaviour (p9c), 7 (p7h) and v2.2.7
until grep -q "p9d .*built\|p9d BUILD" /tmp/log/build-p9d.out; do sleep 2; done; grep -q FAILED /tmp/log/build-p9d.out && exit 1
N=p9d; R=p9c; D=check-0b08274b; O=/home/user/out/$D; mkdir -p $O; J_=/home/user/scripts/j.sh; export PATH=/tmp/steward/bin:$PATH BIN=/home/user/bin; ln -sf /home/user/bin/tcl-$N /tmp/steward/bin/tcl-$N; B=/home/user/bin/tcl
l(){ mkdir -p /tmp/r/wl; cd /tmp/r/wl; cp /mnt/project-files/release-2.2.8/wlist/p.py .
 KNOWN=1 T=k J=1 python3 p.py 8.6 $N $R p7h v227 > $O/wlist-known.txt 2>&1; echo "== KNOWN"; cut -c1-330 $O/wlist-known.txt
 for i in 0 1 2 3 4 5; do PART=$i/6 PROCS=1 T=p$i J=1 python3 p.py 8.6 $N $R p7h v227 > $O/wlist-procs-$i.txt 2>&1; echo "== PROCS $i"; grep "true LOST\|FALSE NEW\|^p\|^v2\|progr" $O/wlist-procs-$i.txt | cut -c1-420; done
 T=a J=1 python3 p.py 9.0 $N $R p7h v227 > $O/wlist-all-9.0.txt 2>&1; echo "== ALL 9.0"; cut -c1-330 $O/wlist-all-9.0.txt; echo LDONE; }
a(){ $J_ $D wcatch-8.6 wcatch python3 p.py 8.6 $N $R p7h; $J_ $D wnest-8.6 wnest python3 p.py 8.6 $N $R p7h; $J_ $D w2290 w2290 python3 p.py 8.6 $N $R; echo ADONE; }
b(){ cd /tmp/steward/run/wdyn; for s in 1 2 3 4 5; do LST=1 SEED=95$s N=300 J=1 python3 p.py 8.6 $N $R p7h v227 > $O/wdyn-lst-$s.txt 2>&1; echo "== wdyn LST $s"; grep "LOST\|FALSE\|false" $O/wdyn-lst-$s.txt | cut -c1-260 | head -8; LST=1 TST=1 SEED=96$s N=300 J=1 python3 p.py 8.6 $N $R p7h > $O/wdyn-tst-$s.txt 2>&1;  echo "== wdyn TST $s"; grep "LOST\|FALSE\|false" $O/wdyn-tst-$s.txt | cut -c1-260 | head -6; done; echo BDONE; }
c(){ mkdir -p /tmp/r/w213; cd /tmp/r/w213; python3 /mnt/project-files/chunk-04/w213/gen.py $B-$N $B-$R $B-p7h $B-v227 > $O/w213.txt 2>&1; echo "CDONE $(tail -3 $O/w213.txt | cut -c1-300)"
J=1 python3 /home/user/scripts/allc.py $N $R > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=1 python3 /home/user/scripts/allc.py $N $R > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt | cut -c1-500; echo TDONE; }
l & a & b & c & wait; echo R9DDONE
