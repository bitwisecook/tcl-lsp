# ren5.py server V: qualified loop variables, computed tails, shared files, and new names that are taken
import sys;V=sys.argv[2];sys.argv=[sys.argv[0],sys.argv[1],V]
import ren;from ren import *
D='namespace eval a {}; namespace eval b {}\n'
L='foreach %s {a::work b::work} {proc %s {} {return hit[namespace current]}}\nputs [a::work][b::work]\n'
H='cd [file dirname [info script]]\n'
T={}
for k,(v,r) in {'g':('::n','$::n'),'gb':('::n','${::n}'),'ns':('::a::v','$::a::v'),'nsr':('a::v','$a::v'),'arr':('::z(x)','$::z(x)'),'arr2':('z(x)','$z(x)'),'pl':('n','$n'),'pb':('n','${n}')}.items():
    T['q.'+k]=({'main.tcl':D+L%(v,r)},'work')
    T['w.'+k]=({'main.tcl':D+'foreach %s {work other} {proc a::%s {} {return hit}}\nputs [a::work][a::other]\n'%(v,r)},'work')
    T['s.'+k]=({'main.tcl':D+'foreach %s {a b} {proc %s::work {} {return hit[namespace current]}}\nputs [a::work][b::work]\n'%(v,r if r[1]=='{' else '${'+r[1:]+'}')},'work')
T['cmd']=({'main.tcl':D+'proc nm x {return $x}\nforeach n {a::work b::work} {proc [nm $n] {} {return hit}}\nputs [a::work][b::work]\n'},'work')
T['cmdt']=({'main.tcl':D+'proc nm x {return $x}\nforeach n {a b} {proc [nm $n]::work {} {return hit}}\nputs [a::work][b::work]\n'},'work')
LB='proc work {} {return hit[namespace current]}\n'
SRC=H+'namespace eval a {source lib.tcl}\nnamespace eval b {%ssource lib.tcl}\n'
T['tk.no']=({'lib.tcl':LB,'main.tcl':SRC%''+'puts [a::work][b::work]\n'},'work')
T['tk.b']=({'lib.tcl':LB,'main.tcl':SRC%'proc fresh {} {return old}; '+'puts [a::work][b::work][b::fresh]\n'},'work')
T['tk.bl']=({'lib.tcl':LB,'main.tcl':SRC%''+'proc b::fresh {} {return old}\nputs [a::work][b::work][b::fresh]\n'},'work')
T['tk.g']=({'lib.tcl':LB,'main.tcl':'proc fresh {} {return old}\n'+SRC%''+'puts [a::work][b::work][fresh]\n'},'work')
T['tk.c']=({'lib.tcl':LB,'main.tcl':SRC%''+'namespace eval c {proc fresh {} {return old}}\nputs [a::work][b::work][c::fresh]\n'},'work')
T['tk.s']=({'main.tcl':'proc work {} {return hit}\nproc fresh {} {return old}\nputs [work][fresh]\n'},'work')
T['tk.al']=({'main.tcl':'proc work {} {return hit}\ninterp alias {} fresh {} work\nputs [work][fresh]\n'},'work')
T['tk.lp']=({'main.tcl':D+'proc b::fresh {} {return old}\n'+L%('n','$n')+'puts [b::fresh]\n'},'work')
T['tk.lp2']=({'main.tcl':D+'foreach n {work fresh} {proc a::$n {} {return hit}}\nputs [a::work][a::fresh]\n'},'work')
ren.T=T
K=[(n,f,m.start()+1,mode) for n,(F,w) in T.items() for f in F for m in re.finditer(r'\b%s\b'%w,F[f]) for mode in ('warm','edit')]
if __name__=='__main__':
    import collections;C=collections.Counter();Z={}
    with ThreadPoolExecutor(5) as e:
        for k,r,d in e.map(one,K):C[r]+=1;Z.setdefault(k[0],collections.Counter())[r]+=1;Z[k[0]].e=str(d)[:120] if r!='ok' else getattr(Z[k[0]],'e','')
    print(ren.b,V,dict(C))
    for n in Z:
        if set(Z[n])!={'ok'}:print(' ',n,dict(Z[n]),Z[n].e)
