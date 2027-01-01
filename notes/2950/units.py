import sys,re
for p in sys.argv[1:]:
    names={};cur=None;callee=None;tot=0;out={};nxt=False
    def nm(s):
        m=re.match(r'\((\d+)\)(?: (.*))?',s)
        if m[2]: names[m[1]]=m[2]
        return names[m[1]]
    for l in open(p,errors='replace'):
        if l.startswith('fn='): cur=nm(l[3:].strip())
        elif l.startswith('cfn='): callee=nm(l[4:].strip())
        elif l.startswith('calls='): n=int(l[6:].split()[0]); nxt=True
        elif nxt:
            nxt=False
            if re.search(r'CompilationUnit>?::build|build_diagnostic_unit|minify::(compact_names|collect_live|fold_static|alias_rep|minify_tcl)',callee) and 'closure' not in callee:
                k=(cur[-70:],callee[-60:]); a=out.setdefault(k,[0,0]); a[0]+=n; a[1]+=int(l.split()[1])
        elif l.startswith(('summary:','totals:')): tot=int(l.split()[1])
    print('##',p,tot/1e6)
    for k,(n,c) in sorted(out.items(),key=lambda x:-x[1][1]): print(f'{100*c/tot:5.1f}% {n:3}',*k,sep=' | ')
