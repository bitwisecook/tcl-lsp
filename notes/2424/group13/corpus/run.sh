#!/usr/bin/env bash
C=/tmp/claude-0/s/176655956270/scratchpad/c2867corpus
cd /home/user/tcl-lsp || exit 1
source scripts/dev/agent-build-env.sh >/dev/null 2>&1
find tmp/tcl8.4.20/tests tmp/tcl8.5.19/tests tmp/tcl8.6.18/tests tmp/tcl9.0.5/tests tmp/tcl9.1.0/tests tmp/tcllib-2.0 -type f \( -name '*.tcl' -o -name '*.test' \) | sort | sed "s#^#$PWD/#" > $C/files.txt
echo "files $(wc -l < $C/files.txt)" | tee $C/summary.txt
for side in base:c15ee09e head:8b6f4ef9; do
  name=${side%%:*} rev=${side##*:}
  git checkout -q --detach $rev || exit 1
  cargo build -p tcl-cli --bin tcl --profile ci > $C/build-$name.log 2>&1; echo "build $name ($rev) exit $?" | tee -a $C/summary.txt
  cp target/ci/tcl $C/tcl-$name
done
git status --short | tee -a $C/summary.txt
for name in base head; do
  rm -rf $C/$name; mkdir -p $C/$name/diag $C/$name/opt
  start=$(date +%s)
  xargs -P 4 -n 1 bash $C/one.sh $C/tcl-$name $C/$name < $C/files.txt
  echo "ran $name in $(( $(date +%s) - start ))s: diag rc $(awk '{print $1}' $C/$name/diag.rc | sort | uniq -c | tr -s ' ' | tr '\n' ';') opt rc $(awk '{print $1}' $C/$name/opt.rc | sort | uniq -c | tr -s ' ' | tr '\n' ';')" | tee -a $C/summary.txt
done
python3 $C/compare.py $C > $C/compare.txt 2>&1; echo "compare exit $?" | tee -a $C/summary.txt
echo "== DONE 2867corpus" | tee -a $C/summary.txt
