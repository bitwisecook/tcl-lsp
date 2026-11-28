#!/bin/bash
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad
cd /home/user/tcl-lsp
for f in $(cut -f4 $S/placed.tsv); do python3 - "$f" <<'PY'
import re,sys
p=sys.argv[1]
try: s=open(p).read()
except FileNotFoundError: sys.exit()
s=re.sub(r'(?m)^#\[allow\(unused_imports\)\]\n(?!\s*(?:pub )?use )','',s)
open(p,'w').write(s)
PY
done
for round in 1 2 3 4 5 6 7 8; do
  CARGO_INCREMENTAL=0 cargo test -p tcl-vm-it --test it_5 --no-run > $S/build.txt 2>&1
  n=$(grep -c "^error" $S/build.txt); echo "round $round: $n errors"
  [ "$n" = 0 ] && break
  python3 $S/tools/rmitem.py $S/build.txt $S/deleted_items.log
done
