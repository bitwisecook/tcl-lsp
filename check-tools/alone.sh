#!/bin/bash
# alone.sh VERSION "KEYS" BUILD... : programs of own/rt.py 25 times each, one after another, against tclsh
V=$1; K=$2; shift 2; d=$(mktemp -d); cd $d; sed '/^D=os/,$d' /tmp/steward/run/own/rt.py > a.py; echo "for k in '$K'.split():open(k+'.tcl','w').write(P[k])" >> a.py; python3 a.py $V x
for k in $K; do w=$(tclsh$V $k.tcl 2>/dev/null | md5sum); for b in "$@"; do for r in tclvm run_script; do q=; [ $r = run_script ] && q=--quiet; n=0; for i in $(seq 25); do [ "$(/home/user/bin/$r-$b --tcl-version $V $q $k.tcl 2>/dev/null | md5sum)" = "$w" ] && n=$((n+1)); done; echo "$V $k $r $b $n of 25"; done; done; done
