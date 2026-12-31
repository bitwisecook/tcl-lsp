"""One variable set by two calls, one of unknown class: W308 must be silent. python3 two_sets.py OUTDIR"""
import sys,os
C='oo::class create A {method onlya {} {return a}}\noo::class create B {}\n'
U={'inst-last':('oo::class create F {method mk {} {A new}}\nset f [F new]','[$f mk]'),'inst-ret':('oo::class create F {method mk {} {return [A new]}}\nset f [F new]','[$f mk]'),'gfac':('oo::class create F {method mk {} {return [A new]}}\nset fac [F new]','[$::fac mk]'),'proc-setlast':('proc ma {} {set v [A new]}','[ma]'),'proc-last':('proc ma {} {A new}','[ma]'),'proc-ret':('proc ma {} {return [A new]}','[ma]'),'lindex':('proc ma {} {list [A new]}','[lindex [ma] 0]')}
K={'proc-last':('proc mb {} {B new}','[mb]'),'proc-ret':('proc mb {} {return [B new]}','[mb]'),'new':('','[B new]'),'cls':('oo::class create H {self method mb {} {return [B new]}}','[H mb]')}
for u,(p,v) in U.items():
    for k,(q,w) in K.items():
        for s,t in {'line':'set o %s\n$o onlya\nset o %s\n','catch':'catch {set o %s; $o onlya}\nset o %s\n','if':'if 1 {set o %s\n$o onlya}\nset o %s\n','loop':'foreach c {0 1} {\nset o %s\n$o onlya\nset o %s\n}\n','before':''}.items():
            body=t%(v,w) if s!='before' else f'set o {w}\nset o {v}\n$o onlya\n'
            open(os.path.join(sys.argv[1],f'{u}.{k}.{s}.tcl'),'w').write(C+p+'\n'+q+'\n'+body)
