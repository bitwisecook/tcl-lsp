#!/usr/bin/env python3
"""rmitem.py BUILD LOG : remove the top-level item enclosing each error location in tcl-vm-it files;
append 'file<TAB>kind<TAB>name' for removed items to LOG. Also strips dangling attributes."""
import re,sys,collections
out=open(sys.argv[1]).read().splitlines(); log=open(sys.argv[2],'a')
hits=collections.defaultdict(set); cur=None
for l in out:
    if l.startswith('error'): cur=l; continue
    m=re.match(r'\s*--> (rust/tcl-vm-it/[^:]+):(\d+):',l)
    if m and cur:
        hits[m.group(1)].add(int(m.group(2))); cur=None
start_re=re.compile(r'^(?:pub(?:\([^)]*\))? )?(?:unsafe )?(fn|struct|enum|impl|static|const|type|trait|thread_local!|mod|use|macro_rules!)\b(.*)')
allowed=set(l.rstrip('\n').split('\t')[3] for l in open('/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/placed.tsv'))
for f,lines in hits.items():
    p='/home/user/tcl-lsp/'+f
    if p not in allowed:
        print('NOT MINE',f,sorted(lines)); continue
    src=open(p).read().split('\n')
    # item spans: from start line to the line where brace/semicolon depth closes
    spans=[]; i=0; n=len(src)
    while i<n:
        m=start_re.match(src[i])
        if m:
            j=i; depth=0; seen=False
            while j<n:
                line=re.sub(r'"(\\.|[^"\\])*"','""',src[j]); line=re.sub(r'//.*','',line)
                depth+=line.count('{')+line.count('(')+line.count('[')-line.count('}')-line.count(')')-line.count(']')
                if '{' in line or '(' in line: seen=True
                if depth<=0 and (line.rstrip().endswith(('}',';','};')) or (not seen and line.rstrip().endswith(';'))): break
                j+=1
            a=i
            while a>0 and re.match(r'\s*(#\[|///)',src[a-1]): a-=1
            name=re.match(r'\s*(\w+)',m.group(2)); spans.append((a,i,j,m.group(1),name.group(1) if name else ''))
            i=j+1
        else: i+=1
    kill=set()
    for ln in lines:
        for a,i,j,kind,name in spans:
            if a<=ln-1<=j:
                if not set(range(a,j+1))<=kill: log.write(f'{f}\t{kind}\t{name}\n')
                kill.update(range(a,j+1))
    src=[l for k,l in enumerate(src) if k not in kill]
    # dangling attributes before a non-item
    s='\n'.join(src)
    s=re.sub(r'(?m)^#\[allow\(unused_imports\)\]\n(?!\s*(?:pub )?use )','',s)
    open(p,'w').write(s)
