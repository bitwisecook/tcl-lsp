#!/usr/bin/env python3
"""reasons.py PLACED FAILING MOVEDNAMES OUT : per module, the deleted tests and the private tcl-vm items they use."""
import re,sys,os,glob,collections,subprocess
S='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad'
O=S+'/orig/rust/tcl-vm/src'
pub=set(); priv=set()
for f in glob.glob(O+'/**/*.rs',recursive=True):
    for m in re.finditer(r'(?m)^\s*(pub(\([^)]*\))? )?(?:const )?(?:unsafe )?(fn|struct|enum|trait|type) (\w+)',open(f).read()):
        (pub if m.group(1) and not m.group(2) else priv).add(m.group(4))
private={w for w in priv-pub if len(w)>=8 and not w.startswith(('original_','native_','test_','assert'))}-{'new','from','default','fmt','eq','clone','drop','invoke','into','next','len','get','set'}
failing=collections.defaultdict(list)
for l in open(sys.argv[2]):
    t=l.strip(); failing[t.rsplit('::',1)[0]].append(t.rsplit('::',1)[1])
moved=set(l.strip() for l in open(sys.argv[3]))
out=open(sys.argv[4],'w')
sys.path.insert(0,S+'/tools')
for line in open(sys.argv[1]):
    mod,src,inline,dst=line.rstrip('\n').split('\t')
    text=open(O+'/'+src).read()
    dels=[n for n in failing[mod] if n not in moved]
    uses=collections.Counter()
    for n in dels:
        m=re.search(r'fn '+re.escape(n)+r'\b',text)
        if not m: continue
        body=text[m.start():m.start()+6000]
        k=body.find('\n#[test]'); body=body if k<0 else body[:k]
        for w in set(re.findall(r'\b([A-Za-z_]\w+)\b',body)):
            if w in private: uses[w]+=1
    top=[w for w,_ in uses.most_common(5)]
    out.write(f'{mod}\t{len(dels)}\t{len(failing[mod])-len(dels)}\t{",".join(top)}\t{" ".join(dels)}\n')
