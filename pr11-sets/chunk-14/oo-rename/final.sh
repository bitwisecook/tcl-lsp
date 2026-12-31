cd /tmp/oo; S=/tmp/sh/lsp-$1; X=$1; export J=${J:-4}; M=/home/user/w3369/tmp/tcllib-2.0/modules
python3 procgen.py $S 8.6 > $X.p86.txt 2>&1
python3 oogen.py $S 8.6 > $X.o86.txt 2>&1
python3 tl.py - $S $M 5 28 ALL > $X.tlord.txt 2>&1
python3 procgen.py $S 9.0,9.1 > $X.p9.txt 2>&1
python3 oogen.py $S 9.0,9.1 > $X.o9.txt 2>&1
python3 elem.py $S > $X.el.txt 2>&1
echo DONE > $X.done
