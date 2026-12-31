O=/home/user/out/check-304d8eae; cd /mnt/project-files/release-2.2.8/wways; w(){ EV=$4 SEED=$2 N=70 J=1 python3 $1.py warn $3 p8u p8r v227 > $O/$1-warn-$2.txt 2>&1; echo "== $1 warn $2 $3 $(grep "^p\|^v\|^LOST\|Error" $O/$1-warn-$2.txt | tr '\n' '|')"; }
(w gen2 1 8.6 ""; w gen 32 9.0 1) & (w gen2 2 9.0 ""; w gen 1 8.6 "") & (w gen 31 8.6 1; w gen2 3 9.1 "") & wait; echo W8UDONE
