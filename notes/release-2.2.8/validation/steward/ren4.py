# ren4.py server V: renames of ensemble subcommands (#2992: other files, calls above the ensemble, inside its namespace, export patterns)
import sys;import ren
from ren import *
N='namespace eval tool {%s}\n';P='proc helper {} {return w}';X={'glob':'namespace export he*','lit':'namespace export helper','star':'namespace export *','two':'namespace export other helper'}
T={}
for x,e in X.items():
    B=N%f'{P}; proc other {{}} {{return o}}; {e}; namespace ensemble create'
    T[f'xf.{x}']=({'lib.tcl':B,'main.tcl':'source [file join [file dirname [info script]] lib.tcl]\nputs [tool helper]\n'},'helper')
    T[f'abv.{x}']=({'main.tcl':'proc main {} {tool helper}\n'+B+'puts [main][tool helper]\n'},'helper')
    T[f'ins.{x}']=({'main.tcl':B+'proc tool::main {} {return [tool helper][helper]}\nputs [tool::main]\n'},'helper')
    T[f'clr.{x}']=({'main.tcl':B+'proc reset {} {namespace eval tool {namespace export -clear}}\nputs [tool helper]\n'},'helper')
for k,m in {'map':'-map {helper ::tool::helper}','mapo':'-map {go ::tool::helper}','sub':'-subcommands {helper other}','cmd':'-command ::t2'}.items():
    c={'mapo':'tool go','cmd':'t2 helper'}.get(k,'tool helper')
    T[k]=({'main.tcl':N%f'{P}; proc other {{}} {{return o}}; namespace export helper other; namespace ensemble create {m}'+f'proc u {{}} {{{c}}}\nputs [{c}][u]\n'},'helper')
T['nest']=({'main.tcl':'namespace eval a {namespace eval b {%s; namespace export *; namespace ensemble create}; namespace export b; namespace ensemble create}\nputs [a b helper]\nputs [a::b helper]\n'%P},'helper')
T['cfg']=({'main.tcl':N%f'{P}; namespace ensemble create'+'namespace ensemble configure tool -map [list helper ::tool::helper]\nputs [tool helper]\n'},'helper')
T['exp2']=({'main.tcl':'namespace eval tool {%s}\nnamespace eval tool {namespace export helper}\nnamespace eval tool {namespace ensemble create}\nputs [tool helper]\n'%P},'helper')
T['pre']=({'main.tcl':N%f'{P}; proc zz {{}} {{return z}}; namespace export *; namespace ensemble create'+'puts [tool hel]\n'},'helper')
T['var']=({'main.tcl':N%f'{P}; namespace export *; namespace ensemble create'+'set c helper\nputs [tool $c]\nputs [tool helper]\n'},'helper')
ren.T=T
K=[(n,f,m.start()+1,mode) for n,(F,w) in T.items() for f in F for m in re.finditer(r'\b%s\b'%w,F[f]) for mode in ('warm','cold','edit')]
if __name__=='__main__':
    if '-c' in sys.argv:
        for n in T:print(n,run(tempfile.mkdtemp(),T[n][0]))
    with ThreadPoolExecutor(6) as e:L=list(e.map(ren.one,K))
    import collections;print(b,V,len(L),collections.Counter(x[1] for x in L))
    for t in('BAD','refused'):print(' ',t,sorted(collections.Counter((k[0],k[3],str(d)[:90]) for k,r,d in L if r==t).items())[:40])
