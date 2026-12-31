cd /tmp/oo; M=/home/user/w3369/tmp/tcllib-2.0/modules; S=$1; X=$2
python3 tl.py $S $S $M 12 99 oo ALL > tlo$X.txt 2>&1 &
J=2 ALL=1 python3 procgen.py $S 8.6 > $X.86.txt 2>$X.86.err
wait
python3 elem.py $S > $X.el.txt 2>&1
python3 oogen.py $S 8.6 > $X.oo.txt 2>&1
