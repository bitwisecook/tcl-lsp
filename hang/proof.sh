#!/bin/bash
# proof.sh NEW OLD OUT: the steward's proof for the repair of the taint hang
N=$1;OLD=$2;O=$3;H=/mnt/project-files/release-2.2.8/wtst/hang;mkdir -p $O;W=$(mktemp -d);cp $H/files/*.tcl $H/{walk,small,tiny,min,plain}.tcl $W/;cd $W
for c in diag opt; do python3 $H/same200.py $N $c 200 10 $W/*.tcl > $O/$c.txt 2>&1; tail -1 $O/$c.txt; done
python3 $H/srv.py $N 10 200 $W/{8.5.00280,walk,small,tiny,min,plain}.tcl > $O/server.txt 2>&1; cat $O/server.txt
