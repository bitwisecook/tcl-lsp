import subprocess,sys,json,itertools,os
from concurrent.futures import ThreadPoolExecutor as T
C="oo::class create A {method onlya {} {}}\noo::class create B {method onlyb {} {}}\n"
bod=['{B new}','{return [B new]}']
cha={'var':'set p mk;proc $p {} {A new}','idx':'proc m[string index k 0] {} {A new}','each':'foreach p {mk} {proc $p {} {A new}}','ali':'proc x {} {A new};set p mk;interp alias {} $p {} x','ren':'proc x {} {A new};set p mk;rename mk {};rename x $p','eval':'set s {proc mk {} {A new}};eval $s','evl':'eval {proc mk {} {A new}}','lit':'proc mk {} {A new}','ns':'namespace eval :: {set p mk;proc $p {} {A new}}','upl':'proc d {n} {uplevel #0 [list proc $n {} {A new}]};d mk','none':''}
use=['set o [mk]\n$o M','[mk] M','proc u {} {set o [mk]; $o M}\nu']
P={}
for (i,b),(k,c),(j,u),m in itertools.product(enumerate(bod),cha.items(),enumerate(use),['onlya','onlyb']):
    P[f'{k}.{i}{j}{m[-1]}']=C+f'proc mk {{}} {b}\n{c}\n'+u.replace('M',m)+'\n'
def one(n,b,d):
    f=f'{d}/{n}.tcl'; open(f,'w').write(P[n])
    e=subprocess.run(['/root/.local/bin/tclsh8.6',f],capture_output=True,text=True).stderr.split('\n')[0]
    o=subprocess.run([b,'diag','--json','--dialect','tcl8.6',f],capture_output=True,text=True).stdout
    return n,e,'W308' in o
import tempfile
for b in sys.argv[1:]:
    d=tempfile.mkdtemp(); F=[];M=[]
    for n,e,w in T(4).map(lambda n:one(n,b,d),P):
        if w and not e: F.append(n)
        if e and not w: M.append(n)
    print(b,len(P),'FALSE',len(F),' '.join(F)); print('  missed',len(M),' '.join(M))
