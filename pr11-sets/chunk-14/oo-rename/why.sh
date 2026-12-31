# why.sh SERVER TL_RESULT : path of each COMPUTED/LISTED refusal
M=/home/user/w3369/tmp/tcllib-2.0/modules
grep -E ' ok refused ' $2 | grep -E "${3:-.}" | grep -E 'values that it computes|compares this' | awk '{print $2}' | xargs -P3 -I{} sh -c 'x={}; f=${x%%:*}; r=${x#*:}; e=$(mktemp); a=$(DBGFLOW=$e timeout 150 python3 /tmp/oo/ren1.py '$1' '$M'/$f $r | grep -o "\`[^ ]*\` to.*" | sed "s/to .zfreshq.*(/(/"); echo "$x $a :: $(grep FLOW $e | tail -1 | cut -c1-420)"; rm $e' 
