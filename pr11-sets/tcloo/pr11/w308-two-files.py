import subprocess,sys,itertools,os,tempfile
from concurrent.futures import ThreadPoolExecutor as T
C="oo::class create A {method onlya {} {}}\noo::class create B {method onlyb {} {}}\n"
S="source [file join [file dirname [info script]] b.tcl]\n"
B={'lit':'proc mk {} {A new}\n','var':'set p mk\nproc $p {} {A new}\n','helper':'proc def n {uplevel #0 [list proc $n {} {A new}]}\ndef mk\n','ren':'proc x {} {A new}\nrename mk {}\nrename x mk\n','litret':'proc mk {} {return [A new]}\n'}
bod={'last':'{B new}','ret':'{return [B new]}'}
P={}
for (k,b),(i,x) in itertools.product(B.items(),bod.items()):
    P[f'main_has_mk.{k}.{i}']=(C+f'proc mk {{}} {x}\n'+S+'set o [mk]\n$o onlya\n',b)
    P[f'main_uses.{k}.{i}']=(C+S+'set o [mk]\n$o onlya\n',f'proc mk {{}} {x}\n'+b)
    P[f'classes_in_b.{k}.{i}']=(f'proc mk {{}} {x}\n'+S+'set o [mk]\n$o onlya\n',C+b)
    P[f'use_in_b.{k}.{i}']=(C+f'proc mk {{}} {x}\n'+b+S,'set o [mk]\n$o onlya\n')
d=tempfile.mkdtemp()
def one(a):
    n,b=a; q=f'{d}/{n}'; os.makedirs(q,exist_ok=True)
    open(q+'/m.tcl','w').write(P[n][0]);open(q+'/b.tcl','w').write(P[n][1])
    e=subprocess.run(['/root/.local/bin/tclsh8.6',q+'/m.tcl'],capture_output=True,text=True).stderr.split('\n')[0]
    r=['W308' in subprocess.run([b,'diag','--json','--dialect','tcl8.6']+f,capture_output=True,text=True).stdout for f in ([q+'/m.tcl'],[q+'/m.tcl',q+'/b.tcl'])]
    return n,e,r
for b in sys.argv[1:]:
    R=list(T(4).map(one,[(n,b) for n in P]))
    print(b,'errors in tclsh',[n for n,e,_ in R if e]); print('  false alone',[n for n,e,r in R if r[0] and not e]); print('  false both',[n for n,e,r in R if r[1] and not e])
