"""Refusals no text explains: SEED= N= [NINE=1] python3 needless.py FILE  (FILE: output of the same gen.py run with ALL=1).
A refusal to a free name is counted when each occurrence of the name is plain code (definition, direct call, variable access) and
replacing them all keeps the output. `unknown receiver` of these: some call's object has a class that needs following (parameter, dict, computed)."""
import sys,re,collections,ast
f=sys.argv[1];sys.argv=['x']
import gen;from renlib import P
def plain(t,w):
    W=re.escape(w)
    for p in(rf'(?m)^(\s*(?:private )?(?:method|forward|renamemethod|deletemethod|export|unexport|filter|classmethod)) {W}\b',rf'(\brenamemethod \w+) {W}\b',rf'(\boo::(?:define|objdefine) \S+ (?:method|deletemethod|export|unexport|forward)) {W}\b',rf'(\{{(?:export|unexport)) {W}\b',rf'(; export) {W}\b',rf'(\bmy) {W}\b(?!\s*\$)',rf'(?m)((?:^|[{{;\[])\s*\$[\w()]+) {W}\b',rf'(?m)((?:^|[{{;\[])\s*\[[^\[\]]*\]) {W}\b',rf'(?m)^(ob\d+) {W}\b',
        rf'(\boo::(?:class|configurable|singleton) create) {W}\b',rf'(\boo::define) {W}\b',rf'(\b(?:superclass|mixin|info class \w+|info object isa typeof \S+)) {W}\b',rf'()(?<![\w:"$]){W} (?=new\b|create\b|make\b|fresh\b)',rf'(\bproc) {W}\b',rf'(?m)^()\s*{W}(?= )',rf'(\{{){W}(?= \$|\}})'):
        t=re.sub(p,r'\1 ',t)
    return not re.search(rf'(?<!\w){W}(?!\w)',t)
n=collections.Counter();ex={};var={'cnt','tab','arr','tot','stat','sec','size','hue'}
for l in open(f):
    m=re.match(r'refused (\S+) (\S+) free (\S+) (\(.*\))$',l)
    if not m:continue
    why,could=ast.literal_eval(m[4]);t='\n'.join(P[m[1]][0].values());w=m[2]
    why=re.sub(r"`[^`]*`",'Q',why).replace('LSP error -32600: ','')[:95]
    k='variable' if w in var else 'plain code' if could and plain(t,w) else 'other places too' if could else 'replacement breaks'
    n[k]+=1;n[k,why]+=1;ex.setdefault((k,why),(m[1],w,m[3]))
print({k:v for k,v in n.items() if isinstance(k,str)})
for k,v in n.most_common():
    if isinstance(k,tuple) and k[0]=='plain code':print(v,k[1],'|',*ex[k])
