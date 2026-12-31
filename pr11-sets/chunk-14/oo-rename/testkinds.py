"""group the output of testgen.py: testkinds.py FILE..."""
import sys,re,collections
c=collections.Counter(); ex={}
def kind(n,w,lab,at):
    g=n[0]; lay,d,*u=n[1:].split('.'); u=u[0] if u else d
    f=at.split(':')[0]
    if u in('read',) or d in('arr','arrset') and g=='c' and w=='net' and not (u=='same' and at.split(':')[0]=='a.test'): return 'A cursor on `net` in testConstraints(net) renames the array'
    bare=(lay in('use','both') and f=='a.test') or (lay in('lib','both','self') and f=='lib.tcl') or lay in('use','both')
    if g=='h' and w=='rm' and lay in('lib','self') and u in('setup','cleanup','word') and d!='nsq': return 'L helper called in -cleanup, defined in another file'
    if g=='m' and w=='cmp' and lay in('lib','both','self') and d!='proc': return 'B file without its own package require tcltest'
    if lab=='taken' and g=='h': return 'C new name is taken by a procedure'
    if g=='m': return 'D match mode given to a wrapper' if w=='near' else 'E procedure name given to a wrapper of customMatch'
    if g=='n': return 'F test name held in a variable and used in -skip'
    if g=='h' and d=='nsq': return 'G helper imported from a namespace'
    if g=='h' and u in('info','err','errg'): return 'I helper name in info commands or in an expected result'
    if g=='h' and u in('conx',): return 'J helper in a constraint expression'
    if g=='h' and u in('wrap','wrapargs','loop','opts','var','quote','subst','slave','file'): return 'H helper in script text that reaches test through a word, list or file'
    if g=='v' and u in('setup','trace'): return 'K variable in -cleanup {unset val}'
    if g=='v' and u=='procset': return 'M ::val in a procedure, val in a test'
    if g=='v' and u=='names': return 'N info vars val'
    if g=='v' and u=='wrap': return 'H helper in script text that reaches test through a word, list or file'
    if bare: return 'B file without its own package require tcltest'
    return 'Z other'
for f in sys.argv[1:]:
    for l in open(f):
        if not l.startswith('BREAK'): continue
        a=l.split(' ',5); lab=a[3].split('=')[0]; k=kind(a[1],a[2],lab,a[4]); c[k]+=1; ex.setdefault(k,[]).append(f'{a[1]} {a[2]} {a[3]} {a[4]}')
for k in sorted(c): print(f'{c[k]:5} {k}   e.g. {ex[k][0]}; {ex[k][-1]}')
for x in ex.get('Z other',[])[:40]: print('   ',x)
