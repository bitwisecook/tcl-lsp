"""group the output of procgen.py: prockinds.py FILE..."""
import sys,collections
c=collections.Counter(); ex={}
def kind(n,w,lab,at):
    g,d,*u=n.split('.'); u=u[0] if u else ''
    f=at.split(':')[0]; two=g in'q r'.split() or d.startswith('two')
    if g=='v':
        if u in('up','up1','evals','upvar0','upblk'): return 'F variable reached by upvar, uplevel or eval "..."'
        if u in('held','loopn','infov','expru'): return 'D the name is only data'
        if u=='dictw': return 'I dict with val'
        if u=='ns': return 'J namespace eval q {set val 8} at the global variable'
        if lab=='taken': return 'E new name is taken'
        return 'A two files: variable declared in a procedure of the other file'
    if g=='n':
        if u in('held','held2'): return 'D the name is only data'
        if u=='info' or u=='infov': return 'D the name is only data'
        if u=='arr': return 'E new name is taken'
        if u=='ens' and w=='box': return 'H ensemble command, namespace renamed'
        if u=='code': return 'K [namespace eval box {namespace code get}]'
        if u=='upvar': return 'L namespace upvar box cnt c'
        if u=='global' or u=='variable': return 'M global box::cnt, variable ::box::cnt'
        if two and w=='get': return 'B two files: started at the word in namespace export'
        if two: return 'A two files: variable declared in a procedure of the other file'
        return 'Z other'
    if d=='ren' and lab=='taken': return 'E new name is taken'
    if w=='n' and d=='ens': return 'H ensemble command, namespace renamed'
    if w=='n': return 'D the name is only data'
    if d=='ens' and u in('alias','cor','slave','tail','trace','tracel','tracex'): return 'G ensemble subcommand in a command prefix'
    if u in('applyx','arr','cmd','cmdb','cmds','name','dict','each','eachn','evals','exp','lset','ret','subst','with','withl','def'): return 'C the name in a word that runs later'
    if two and d=='imp': return 'B two files: started at the word in namespace export'
    if lab=='taken': return 'E new name is taken'
    return 'Z other'
for f in sys.argv[1:]:
    for l in open(f):
        if not l.startswith('BREAK'): continue
        a=l.split(' ',5); lab=a[3].split('=')[0]; k=kind(a[1],a[2],lab,a[4]); c[k]+=1; ex.setdefault(k,[]).append(f'{a[1]} {a[2]} {a[3]} {a[4]}')
for k in sorted(c): print(f'{c[k]:5} {k}   e.g. {ex[k][0]}; {ex[k][-1]}')
for x in ex.get('Z other',[])[:40]: print('   ',x)
