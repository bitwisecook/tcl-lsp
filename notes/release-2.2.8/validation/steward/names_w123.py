# p.py new old: W123 (unknown command) against tclsh, for definitions, renames, imports, deletions in namespaces and bodies
import subprocess,sys,re,itertools
from concurrent.futures import ThreadPoolExecutor
D={'gp':'proc foo {} {return g}','np':'namespace eval n {proc foo {} {return n}}','nq':'namespace eval n {}; proc ::n::foo {} {return n}','ex':'namespace eval l {namespace export foo; proc foo {} {return l}}','two':'proc foo {} {return g}\nnamespace eval n {proc foo {} {return n}}'}
A={'none':'','rg':'rename foo bar','rgd':'rename foo {}','rn':'namespace eval n {rename foo bar}','rnd':'namespace eval n {rename foo {}}','rnq':'rename ::n::foo ::n::bar','rng':'rename ::n::foo bar','im':'namespace import ::l::foo','imn':'namespace eval n {namespace import ::l::foo}','imd':'namespace import ::l::foo; namespace delete l','imf':'namespace import ::l::foo; namespace forget ::l::foo','imr':'namespace import ::l::foo; rename ::l::foo {}','imrr':'namespace import ::l::foo; rename ::l::foo ::l::zip','imw':'namespace eval n {namespace import ::l::*}','nd':'namespace delete n','pa':'namespace eval n {namespace path ::l}','imc':'catch {namespace import ::l::foo}','imi':'if {1} {namespace import ::l::foo}','imp':'proc init {} {uplevel #0 {namespace import ::l::foo}}; init','rp':'proc init {} {rename ::foo ::bar}; init','rpn':'proc init {} {rename ::foo ::bar}','ndp':'proc init {} {namespace delete ::n}; init','al':'interp alias {} foo {} ::l::foo','ald':'interp alias {} foo {} puts; interp alias {} foo {}','rex':'namespace eval n {namespace import ::l::foo; namespace export foo}; namespace import ::n::foo','rd':'rename foo {}; proc foo {} {return again}'}
C={'g':'foo','q':'::foo','nn':'namespace eval n {foo}','nq':'n::foo','lq':'l::foo','b':'bar','nb':'namespace eval n {bar}','nbq':'::n::bar','pr':'proc u {} {foo}; u','npr':'namespace eval n {proc u {} {foo}}; n::u','sub':'puts [foo]','ap':'apply {{} {foo} ::n}','cb':'after 0 foo; update','ev':'eval {foo}'}
X={f'{d}.{a}.{c}':D[d]+'\n'+(A[a]+'\n' if A[a] else '')+C[c]+'\n' for d in D for a in A for c in C}
def f(k):
    p=f't/{k}.tcl';n=X[k].count('\n');open(p,'w').write(X[k])
    r=subprocess.run(['/usr/local/bin/tclsh8.6',p],capture_output=True,text=True,timeout=15);m=re.search(r'\(file ".*?" line (\d+)\)',r.stderr);u=re.match(r'invalid command name "(.*?)"',r.stderr) 
    if r.returncode and not(u and m and int(m[1])==n):return k,'other',None
    o=[]
    for b in sys.argv[1:]:
        d=subprocess.run(['../../bin/tcl-'+b,'diag','--enable','W123','--dialect','tcl8.6',p],capture_output=True,text=True).stdout
        o.append(any(int(m[1])==n for m in re.finditer(r':(\d+):\d+: \w+ +W123',d)))
    return k,('fails' if u or 'invalid command' in r.stderr else 'clean'),o
with ThreadPoolExecutor(6) as e:L=list(e.map(f,X))
import collections;c=collections.Counter((t,tuple(o) if o else None) for k,t,o in L);print(len(L),sys.argv[1:])
for z,v in sorted(c.items(),key=str):print(z,v)
for t,o,n in(('clean',[True,False],'NEW FALSE'),('fails',[False,True],'LOST'),('clean',[True,True],'false in both'),('fails',[False,False],'missed in both')):
    x=[k for k,a,b in L if a==t and b==o];print(n,len(x),x[:18])
