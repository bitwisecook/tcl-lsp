O=/home/user/out/check-9fd837e4; B=/mnt/project-files/release-2.2.8/wbig/big.py
NAMES=2 IDLE=1 LIM=400 python3 -u $B tcllib p10ff > $O/times-p10ff.txt 2>&1
NAMES=3 IDLE=1 LIM=600 python3 -u $B tcllib v227 > $O/times-v227.txt 2>&1
NAMES=3 IDLE=1 LIM=600 python3 -u $B tcllib p10ru > $O/times-p10ru.txt 2>&1
