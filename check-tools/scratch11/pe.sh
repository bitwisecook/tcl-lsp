O=/home/user/out/check-9fd837e4; P=/mnt/project-files/release-2.2.8/wbig/block2.py; export EDIT=proc
for b in v227 p10ff p10ru; do timeout 900 python3 -u $P $b only 180 $O/stacks-$b-proc.txt > $O/block-$b-proc.txt 2>&1; done
unset EDIT; timeout 900 python3 -u $P v227 only 90 $O/stacks-v227-only.txt > $O/block-v227-only.txt 2>&1
