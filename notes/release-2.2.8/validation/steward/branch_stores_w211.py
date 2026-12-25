# stores in a branch ahead of a call the file does not show: rust's W211/W220 must stay, named variables may go silent
import subprocess,itertools,sys,re
V={'c':'1','call':'[unseen $c]','calln':'[unseen]','lst':'[list 1 2]','ex':'[expr {$c+1}]','cat':'[catch {unseen}]','par':'$c'}
B={'if':'if {$c} {set q %s}','ife':'if {$c} {set q %s} else {set r 1; puts $r}','sw':'switch $c {a {set q %s} default {}}','wh':'while {$c} {set q %s; break}','fe':'foreach i $c {set q %s}','ca':'catch {set q %s}','nif':'if {$c} {if {$c>1} {set q %s}}','la':'if {$c} {lappend q %s}','inc':'if {$c} {set q %s; append q 1}'}
A={'un':'unseen $c','un2':'unseen 2','ret':'return [unseen $c]','ifc':'if {[unseen $c]} {return 1}','ns':'::a::unseen $c','two':'unseen $c; other 3','nm':'unseen q','cmp':'unseen $c$c','ex':'puts [unseen [other $c]]','dyn':'$c x','none':'return 1'}
bins=sys.argv[1:];n=0;L=[]
import os;os.makedirs('t14',exist_ok=True)
for (v,vv),(b,bb),(a,aa) in itertools.product(V.items(),B.items(),A.items()):
    f=f't14/{v}.{b}.{a}.tcl';open(f,'w').write('proc p {c} {\n    '+bb%vv+'\n    '+aa+'\n}\np 1\n');L.append(f)
R={}
for b in bins:
    R[b]={}
    for i in range(0,len(L),60):
        o=subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl8.6']+L[i:i+60],capture_output=True,text=True).stdout
        for m in re.finditer(r't14/(\S+)\.tcl:(\d+):\d+: \w+ +(W21[0-9]|W220) ',o):R[b].setdefault(m[1],set()).add((m[3],m[2]))
import collections
n=bins[0]
for o in bins[1:]:
    lost=[k for k in R[o] if R[o][k]-R[n].get(k,set())];new=[k for k in R[n] if R[n][k]-R[o].get(k,set())]
    print(len(L),n,'against',o,'lost',len(lost),collections.Counter(k.split('.')[2] for k in lost),lost[:10],'new',len(new),new[:8])
