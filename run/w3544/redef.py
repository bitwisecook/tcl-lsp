# redef.py bins: W210 when the file replaces a builtin that a nested script uses. Tcl decides whether the read raises.
import subprocess,itertools,re,sys,collections,os
from concurrent.futures import ThreadPoolExecutor
DEF={'set0':'proc set args {return 1}','setw':'rename set _set; proc set args {uplevel 1 [linsert $args 0 _set]}','if0':'proc if args {return 0}','foreach0':'proc foreach args {return 0}','catch0':'proc catch args {return 0}','incr0':'proc incr args {return 1}','lappend0':'proc lappend args {return 1}','puts':'proc puts args {}','clock':'proc clock args {return 1}','renset':'rename lappend _l; proc lappend args {return 1}','alias':'interp alias {} incr {} list','none':''}
BODY={'set':'set a 1','setq':'"set" a 1','setb':'{set} a 1','setg':'::set a 1','if':'if {1} {set a 1}','ifx':'if {$x} {set a 1}','ifs':'if {$x} {set s [clock a]}\nset a 1','fe':'foreach q {1 2} {set a $q}','incr':'incr a','lap':'lappend a 1','lapif':'if {$x} {lappend a 1} else {lappend a 2}','sub':'list [set a 1]','subi':'list [incr a]','cl':'clock b; set a 1','semi':'clock b;set a 1;if {$x} {set z 1}','pu':'puts [clock a]\nif {$x} {set z 1}\nset a 1'}
H={'c':'catch {%s}\nlist $a','cr':'catch {%s} r\nlist $a','ifc':'if {[catch {%s} r]} {list b}\nlist $a','sb':'list [catch {%s}]\nlist $a','ev':'eval {%s}\nlist $a','evs':'list [eval {%s}]\nlist $a','ifs':'list [if 1 {%s}]\nlist $a'}
P={f'{d}.{b}.{h}':(dd+'\n' if dd else '')+'proc q {x} {\n'+hh.replace('%s','\n'+bb+'\n')+'\n}\nq 1\n' for (d,dd),(b,bb),(h,hh) in itertools.product(DEF.items(),BODY.items(),H.items())}
os.makedirs('tre',exist_ok=True)
for k,s in P.items():open(f'tre/{k}.tcl','w').write(s)
K=sorted(P)
def tc(k):
    try:r=subprocess.run(['tclsh8.6',f'tre/{k}.tcl'],capture_output=True,text=True,timeout=5,stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:return k,None
    return k,'"a": no such variable' in r.stderr
with ThreadPoolExecutor(5) as e:T=dict(e.map(tc,K))
S={}
for b in sys.argv[1:]:
    S[b]=set()
    def go(L):return subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl8.6']+[f'tre/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(5) as e:
        for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]):S[b]|=set(re.findall(r"tre/(\S+)\.tcl:\d+:\d+: \w+ +W210 +Variable 'a'",o))
    f=[k for k in K if k in S[b] and T[k] is False];m=[k for k in K if T[k] and k not in S[b]]
    print(b,len(K),'raises',sum(map(bool,T.values())),'false',len(f),collections.Counter(k.split('.')[0] for k in f).most_common(6),'missed',len(m),collections.Counter(k.split('.')[0] for k in m).most_common(12))
n=sys.argv[1]
for o in sys.argv[2:]:
    a=sorted(k for k in S[n]-S[o] if T[k] is False);l=sorted(k for k in S[o]-S[n] if T[k]);print('vs',o,'new false',len(a),a[:12],'lost',len(l),l[:20])
