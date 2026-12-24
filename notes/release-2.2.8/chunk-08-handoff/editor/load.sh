b=$1; t=$2; fails=0
for r in $(seq 8); do pids=; for k in $(seq 24); do $b --exact $t >/dev/null 2>&1 & pids="$pids $!"; done; for p in $pids; do wait $p || fails=$((fails+1)); done; done; echo "fails $fails / 192"
