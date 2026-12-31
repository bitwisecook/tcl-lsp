cd /tmp/oo; S=$1; X=$2
J=3 ALL=1 python3 procgen.py $S 8.6 > $X.86.txt 2>$X.86.err
python3 elem.py $S > $X.el.txt 2>&1
python3 oogen.py $S 8.6 > $X.oo.txt 2>&1
echo done > $X.done
