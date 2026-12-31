# all2.sh SERVER TAG VERSION: every set on one version, 3 at a time
cd /tmp/oo; export J=2; t=$2.${3%%,*}
{ echo "cd wname; EACH=1 KIND=proc,ns,var python3 gen.py $1 $3 > $t.w1.txt"
for s in 1 2 3; do echo "cd wname; KIND=proc,ns,var SEED=$s N=100 python3 gen.py $1 $3 > $t.wr$s.txt"; done
echo "python3 elsegen.py $1 $3 > $t.else.txt"; echo "python3 pat.py $1 $3 > $t.pat.txt"
for k in up proc oo out; do echo "python3 ${k}gen.py $1 $3 > $t.$k.txt"; done
echo "python3 lifegen.py $1 $3 '^(v|e|e2|e3|o)\.' > $t.life.txt"; } | xargs -P3 -d '\n' -I{} sh -c '{} 2>&1'
echo DONE > $t.done
