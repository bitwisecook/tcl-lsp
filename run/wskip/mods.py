"""mods: renames in one Tcllib module's folder, another file edited just before each. python3 mods.py BUILD OUT.json MODULE...   K=12 names a module, SEED=1
Each step types into another file (lines on top, a new use of the name, a use taken away, a renamed definition), asks for the rename at once (early), again after the server came to rest (calm).
WRONG: an early or calm edit doesn't stand on the old name in the current text. LATE: early and calm differ. compare: python3 mods.py cmp NEW.json OLD.json"""
import sys,re,os,json,time,random,pathlib,collections
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
if sys.argv[1]=='cmp':
    a,b=(json.load(open(x)) for x in sys.argv[2:4]);C=collections.Counter();kd=lambda x:'refused' if isinstance(x,str) else 'made'
    for k in a:
        if k not in b:continue
        for w in('early','calm'):
            x,y=a[k][w],b[k][w];C[w,kd(x),kd(y),'same' if x==y else 'DIFF']+=1
            if x!=y and w=='calm':print('DIFF',k,'\n  new',str(x)[:400],'\n  old',str(y)[:400])
    print('TOTAL',len(a),*sorted(C.items()),'seconds early new',round(sum(r['s'] for r in a.values())),'old',round(sum(r['s'] for r in b.values())));raise SystemExit
B,OUT,*M=sys.argv[1:];root=pathlib.Path('/tmp/steward/tcllib-src/modules').resolve();K=int(os.environ.get('K','12'));SEED=int(os.environ.get('SEED','1'));o={};ST=collections.Counter()
def rest(C):
    end=time.time()+240;n=-1;q=time.time()
    while time.time()<end:
        p=len(C.diagnostic_publications())
        if p!=n:n=p;q=time.time()
        elif time.time()-q>.5 and C.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=240) and len(C.diagnostic_publications())==n:return
        time.sleep(.05)
    print('no rest',flush=True)
for mod in M:
    d=root/mod;F=sorted(p for p in d.rglob('*.tcl') if p.name!='pkgIndex.tcl');X={p:p.read_text(errors='replace') for p in F}
    if len(F)<2:continue
    R=random.Random(f'{SEED}{mod}');P=[(k,p,m[1]) for p in F for k,r in(('proc',r'^\s*proc (?:[\w:]*::)?([A-Za-z_]\w*) '),('method',r'^\s*method ([a-z]\w*) '),('var',r'^\s*variable ([a-z]\w*)'),('class',r'^\s*(?:oo::)?class create (?:[\w:]*::)?([A-Za-z]\w*)')) for m in re.finditer(r,X[p],re.M)]
    G=collections.defaultdict(list)
    for x in P:G[x[0]].append(x)
    S=[G[k].pop(R.randrange(len(G[k]))) for i in range(9*K) for k in [(['method']*3+sorted(G))[i%(3+len(G))]] if G[k]][:K]
    with T.LspSession(d,pathlib.Path('/home/user/bin/tcl-lsp-server-'+B),300) as s:
        C=s.client;nt=C.send_notification;ver={}
        def opn(p):
            if p not in ver:ver[p]=1;nt('textDocument/didOpen',{'textDocument':{'uri':p.as_uri(),'languageId':'tcl','version':1,'text':X[p]}})
        def typ(p,t):ver[p]+=1;X[p]=t;nt('textDocument/didChange',{'textDocument':{'uri':p.as_uri(),'version':ver[p]},'contentChanges':[{'text':t}]})
        rest(C)
        def ask(p,kind,n):
            pat={'proc':rf'^\s*proc (?:[\w:]*::)?({n}) ','method':rf'^\s*method ({n}) ','var':rf'^\s*variable ({n})\b','class':rf'^\s*(?:oo::)?class create (?:[\w:]*::)?({n})\b'}[kind];m=re.search(pat,X[p],re.M);i=m.start(1);t=X[p];l=t.count('\n',0,i);c=i-(t.rfind('\n',0,i)+1)
            try:r=C.send_request('textDocument/rename',{'textDocument':{'uri':p.as_uri()},'position':{'line':l,'character':c},'newName':'zfresh'},timeout=300) or {}
            except RuntimeError as e:return 'refused '+re.sub(r'\s+',' ',str(e))[:300]
            E=sorted({(u,e['range']['start']['line'],e['range']['start']['character'],e['range']['end']['character']) for u,x in(r.get('changes') or {}).items() for e in x}|{(x['textDocument']['uri'],e['range']['start']['line'],e['range']['start']['character'],e['range']['end']['character']) for x in r.get('documentChanges') or [] if 'edits' in x for e in x['edits']});U={q.as_uri():q for q in F}
            for u,l,c,e in E:
                if u in U and X[U[u]].split('\n')[l].encode('utf-16-le')[2*c:2*e].decode('utf-16-le').strip('${}').split('(')[0].rsplit('::',1)[-1]!=n:ST['WRONG']+=1;print('WRONG',mod,n,U[u].name,l+1,c+1,repr(X[U[u]].split('\n')[l][:90]),flush=True)
            return [[u.rsplit('/modules/',1)[-1],l,c] for u,l,c,_ in E]
        for i,(kind,p,n) in enumerate(S):
            opn(p);H=[q for q in F if q!=p and re.search(rf'\b{n}\b',X[q])];q=R.choice(H if H and R.random()<.75 else [z for z in F if z!=p]);opn(q);rest(C);t=X[q];a=R.choice(['top','use','gone','def'])
            if a=='top':t='# one\n# two\n'*R.randint(1,3)+t
            elif a=='use':t+=f'\n{n} a b\n' if kind=='proc' else f'\nproc zq{i} {{o}} {{$o {n}}}\n' if kind=='method' else f'\nputs ${n}\n' if kind=='var' else f'\n{n} new\n'
            elif a=='gone':
                L=t.split('\n');W=[j for j,x in enumerate(L) if re.search(rf'\b{n}\b',x) and not re.search(r'[{}\\]',x)]
                if W:L[R.choice(W)]='# gone';t='\n'.join(L)
                else:t='\n\n\n'+t
            else:t=f'proc zd{i} {{}} {{return 1}}\n'+t+f'\n# {n}\n'
            typ(q,t);z=time.time();e=ask(p,kind,n);z=time.time()-z;rest(C);c=ask(p,kind,n);ST['n']+=1;ST['made' if isinstance(c,list) else 'refused']+=1
            if e!=c:ST['LATE']+=1;print('LATE',mod,kind,n,a,q.name,'\n  early',str(e)[:300],'\n  calm',str(c)[:300],flush=True)
            o[f'{mod} {kind} {p.name} {n} {a} {q.name} {i}']={'early':e,'calm':c,'s':z};json.dump(o,open(OUT,'w'),indent=0)
    print('==',mod,dict(ST),flush=True)
print('TOTAL',B,dict(ST))
