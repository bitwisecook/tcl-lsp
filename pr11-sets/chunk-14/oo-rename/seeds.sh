# seeds.sh SERVER TAG VERSION FIRST LAST: the cloud's random programs, one seed at a time
cd /tmp/oo/wname; export J=3
for s in $(seq $4 $5); do KIND=proc,ns,var SEED=$s N=100 python3 gen.py $1 $3 > $2.${3%%,*}.wr$s.txt 2>&1; done
echo DONE > $2.${3%%,*}.seeds.done
