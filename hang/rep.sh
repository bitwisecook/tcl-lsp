#!/bin/bash
# rep.sh N LIMIT FILE DIALECT BUILD:CMD... : how many of N runs exceed LIMIT seconds
N=$1;L=$2;F=$3;D=$4;shift 4
for x in "$@"; do b=${x%%:*};c=${x#*:}; n=$(seq $N | xargs -P4 -I{} sh -c "timeout $L /home/user/bin/tcl-$b $c --dialect tcl$D $F >/dev/null 2>&1; [ \$? = 124 ] && echo H" | wc -l); echo "$(basename $F) $b $c: hung $n of $N"; done
