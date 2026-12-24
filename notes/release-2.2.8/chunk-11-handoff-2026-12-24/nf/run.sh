S=/tmp/claude-0/s/431848719114/scratchpad; cd $S/nf
for v in $2; do o=; for f in *.tcl; do $S/bin/$1 opt --profile full --dialect tcl$v $f > /dev/shm/no.tcl; cmp -s <($S/pin/tclsh$v < $f 2>&1) <($S/pin/tclsh$v < /dev/shm/no.tcl 2>&1) || o="$o ${f%.tcl}"; done; echo "$1 $v wrong:$o"; done
