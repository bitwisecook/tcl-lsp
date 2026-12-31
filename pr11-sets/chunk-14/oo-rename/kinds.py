"""group the output of oogen.py: kinds.py FILE..."""
import sys,collections
K=collections.OrderedDict()
def kind(n,w,lab):
    g,d,u=n.split('.')[0],n.split('.')[1],n.split('.')[-1]
    if d.startswith('two'): return 'X two files'
    if lab=='case' and g in 'mink' and w!='Help': return 'A new name changes the export'
    if lab=='taken': return 'B new name is taken'
    if g=='m':
        if u in('objover',) : return 'C oo::objdefine redefines the method'
        if u=='objfwd': return 'D oo::objdefine obj forward go my work'
        if d in('abstract','sibling') : return 'E my work in a superclass that does not define it'
        if d=='del': return 'F deletemethod'
        if u in('exp','cmd','alias','trace'): return 'G object and method in a list'
        if u=='evals': return 'H object and method in a string'
        if u=='info': return 'I name compared with info object methods'
        if d in('proc','loop'): return 'J class or method made by a proc or loop'
        return 'Z other'
    if g=='i': return 'E my work in a superclass that does not define it' if d=='mix' else 'K my $m in an object method'
    if g=='v':
        if d in('late','late2'): return 'L variable declared after the constructor or in its own oo::define'
        if u in('eval','evalp'): return 'M my eval'
        if u in('nsv','nsv2'): return 'N [self namespace]::cnt'
        if u in('held','loopn','local'): return 'O variable name in a word'
        if u=='up': return 'P variable name passed to upvar'
        return 'Z other'
    if g=='k': return 'Q class name in a value' if u in('loop','list','dict','arg') else 'R '+n if d=='ns' else 'S info object isa class' if u=='isac' else 'Z other'
    if g=='p': return 'T property name in a value'
    return 'U classmethod called on an instance' if g=='n' and d.startswith('cm') else 'E my work in a superclass that does not define it' if d=='abs' else 'Z other'
c=collections.Counter(); ex={}
for f in sys.argv[1:]:
    for l in open(f):
        if not l.startswith('BREAK'): continue
        a=l.split(' ',5); lab=a[3].split('=')[0]; k=kind(a[1],a[2],lab); c[k]+=1; ex.setdefault(k,[]).append(a[1]+' '+a[3]+' '+a[4])
for k in sorted(c): print(f'{c[k]:5} {k}   e.g. {ex[k][0]}; {ex[k][-1]}')
