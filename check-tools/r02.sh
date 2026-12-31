# 02's W210 commits for 10, 2007fc0a20 (p9e2), against c9c6c3174b (p9e), 7 and v2.2.7
N=p9e2; until grep -q "$N .*built\|FAILED" /tmp/log/build-$N.out; do sleep 1; done; grep -q FAILED /tmp/log/build-$N.out && exit 1
O=/home/user/out/check-2007fc0a; mkdir -p $O; export BIN=/home/user/bin; W=/mnt/project-files/release-2.2.8; mkdir -p /tmp/r/wl; cd /tmp/r/wl; cp $W/wlist/p.py .; L=$W/wlist/lost-c9c6c317
python3 - > $O/lost56.txt <<P
import glob,re,subprocess
F=sorted(glob.glob('$L/[0-9]-l.*.tcl'));n=0
for f in F:
    v=re.search(r'# Tcl (\S+);',open(f).read())[1];ln=int(f[:-4].split('-')[-1]);L=open(f).read().split('\n')
    rd=[i for i,x in enumerate(L,1) if re.search(r'; #\d+$',x)]
    o=subprocess.run(['$BIN/tcl-$N','diag','--enable','W210','--dialect','tcl'+v,f],capture_output=True,text=True).stdout
    w={int(x) for x in re.findall(r'\.tcl:(\d+):\d+: \w+ +W210 ',o)}&set(rd);n+=bool(w);print('warns' if w else 'SILENT',f.split('/')[-1],'|',' ; '.join(x for x in L[1:] if x and not x.startswith(('global','set c [','foreach x_','proc go','}','go ')))[:200])
print('warned again',n,'of',len(F))
P
tail -1 $O/lost56.txt
k(){ KNOWN=1 T=k2 J=1 python3 p.py 8.6 $N p9e p7h v227 > $O/wlist-known.txt 2>&1; echo "== KNOWN"; cut -c1-200 $O/wlist-known.txt; for i in 0 1 2; do PART=$i/6 PROCS=1 T=q$i J=1 python3 p.py 8.6 $N p9e p7h v227 > $O/wlist-procs-$i.txt 2>&1; echo "== PROCS $i"; grep "true LOST\|FALSE NEW" $O/wlist-procs-$i.txt | cut -c1-200; done; echo KDONE; }
g(){ for q in "$@"; do set -- $q; env ${3:-A=1} SEED=$1 N=120 J=1 python3 $W/wlist/gen.py $2 $N p9e p7h v227 > $O/list-$1.txt 2>&1; echo "== list $1 $2 $3"; grep "LOST\|false NEW\|^p\|Error" $O/list-$1.txt | cut -c1-220; done; echo GDONE; }
o(){ for q in "$@"; do set -- $q; env $3 SEED=$1 N=250 J=1 python3 $W/wswopt/gen.py $2 $N p9e > $O/opt-$1.txt 2>&1; echo "== opt $1 $2 $3 | $(tail -3 $O/opt-$1.txt | cut -c1-200 | tr '\n' '|')"; done; echo ODONE; }
k & g "1 8.6 FORMS=1" "7 9.0 FORMS=1" "11 8.6 FORMS=1" "12 9.0 FORMS=1" "31 8.6" & g "6 8.6 FORMS=1" "3 9.0 FORMS=1" "13 8.6 FORMS=1" "14 9.1 FORMS=1" "32 9.0" & o "101 8.6 ODD=1" "102 9.0 ODD=1" "103 8.6 A=1" "104 9.0 A=1" "105 8.6 ODD=1" "106 8.6 A=1" "107 8.6 ODD=1" "108 8.6 A=1" & wait; echo R02DONE
