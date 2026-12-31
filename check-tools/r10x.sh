N=p10x; until grep -q "$N .*built\|FAILED" /tmp/log/build-$N.out; do sleep 1; done; grep -q "BUILD FAILED" /tmp/log/build-$N.out && exit 1
O=/home/user/out/check-aa832c72; mkdir -p $O; cd /tmp; W=/mnt/project-files/release-2.2.8
WHO=1 python3 $W/wirule/p.py $N p10m p10y v227 > $O/irules.txt 2>&1; echo "== irules"; head -14 $O/irules.txt | cut -c1-330
python3 $W/wlist/own-frame/table.py $N p10y > $O/own-frame.txt 2>&1; cat $O/own-frame.txt; python3 /tmp/r/m11/k.py v227 p10m p10y $N > $O/forms.txt; cat $O/forms.txt
for x in "files-src src" "files-wide wide"; do set -- $x; s=; [ $2 = wide ] && s=-wide; FILES=/tmp/steward/run/$1 SUF=$s python3 /home/user/scripts/rawc.py /tmp/r/raw10 $N p10y p10m > $O/raw-$2.txt 2>&1; echo "== $2 exit $?"; grep '^==' $O/raw-$2.txt; done; echo R10XDONE
