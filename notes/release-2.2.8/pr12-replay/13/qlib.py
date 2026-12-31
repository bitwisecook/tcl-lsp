"""Apply every edit the language server offers for generated programs, and run each result in Tcl.

usage: SERVER VERSIONS MODULE [REGEX]   env: J jobs, OUT json lines file
A module fills P: name -> text. A program must run without a server fault; its output, result and error are compared.
"""
import sys,re,os,json,pathlib,subprocess,tempfile,collections,shutil,importlib,hashlib
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.environ.get('PROBE','/home/user/w3371/.claude/skills/tcl-probe'))
import tcl_probe as T
P={}
def add(name,text):
    assert name not in P or P[name]==text,name
    P[name]=text
CACHE={}
WRAP='fconfigure stdout -encoding utf-8; fconfigure stderr -encoding utf-8; set ::argv {}; set ::argv0 main.tcl; set __c [catch {source %s} __m]; puts "\\nEND $__c $__m"'
def run(text,v):
    k=(v,hashlib.md5(text.encode()).digest())
    if k in CACHE: return CACHE[k]
    with tempfile.TemporaryDirectory(dir='/dev/shm') as d:
        pathlib.Path(d,'main.tcl').write_bytes(text.encode()); src='-encoding utf-8 main.tcl' if v>'8.4' else 'main.tcl'
        pathlib.Path(d,'w.tcl').write_text(WRAP%src)
        try: r=subprocess.run(['tclsh'+v,'w.tcl'],capture_output=True,timeout=10,cwd=d,stdin=subprocess.DEVNULL); o=(r.returncode,r.stdout.decode('utf8','replace'),r.stderr.decode('utf8','replace'))
        except subprocess.TimeoutExpired: o=(99,'','timeout')
    CACHE[k]=o; return o
def pos(t,i):
    l=t.count('\n',0,i); s=t.rfind('\n',0,i)+1
    return {'line':l,'character':len(t[s:i].encode('utf-16-le'))//2}
def balanced(s):
    d=0
    for c in s:
        if c in '{[(': d+=1
        if c in '}])': d-=1
        if d<0: return False
    return d==0
def selections(t):
    out=set()
    for m in re.finditer(r'(?<!\\)\[',t):          # bracketed substitutions, with and without the brackets
        d=0
        for j in range(m.start(),len(t)):
            if t[j]=='[': d+=1
            if t[j]==']': d-=1
            if d==0: break
        if d==0: out|={(m.start(),j+1),(m.start()+1,j)}
    for m in re.finditer(r'(?<!\\)\{([^{}\n]*)\}',t): out|={(m.start(),m.end()),(m.start(1),m.end(1))}
    for m in re.finditer(r'"[^"\n]*"',t): out.add((m.start(),m.end()))
    for m in re.finditer(r'\$[\w:]+(\([^)\n]*\))?',t): out.add((m.start(),m.end()))
    for m in re.finditer(r'(?<=[ {(])[^ {}()"\n]+ (==|!=|<|>|<=|>=|eq|ne|in|ni|\+|-|\*|&&|\|\|) [^ {}()"\n]+',t): out.add((m.start(),m.end()))
    starts=[0]+[m.end() for m in re.finditer('\n',t)]
    lines=t.split('\n')
    for i in range(len(lines)):
        for n in (1,2,3):
            if i+n>len(lines): break
            blk='\n'.join(lines[i:i+n])
            if blk.strip() and balanced(blk):
                a=starts[i]+len(lines[i])-len(lines[i].lstrip()); b=starts[i]+len(blk.rstrip('\r\n ')) 
                out.add((a,b))
    return sorted(x for x in out if x[0]<x[1])
def cursors(t):
    return sorted({m.start() for m in re.finditer(r'(?:(?<=^)|(?<=[\s;{\["]))[^\s;{}\[\]"]',t,re.M)})
def diags(s,uri,n=0): return s.diagnostics_for(uri,30).get('diagnostics',[])
def codes_at(ds,rng):
    f=lambda p:(p['line'],p['character'])
    return sorted({str(d.get('code')) for d in ds if f(d['range']['start'])<=f(rng['end']) and f(rng['start'])<=f(d['range']['end'])})
def actions(s,uri,rng,ds):
    r=s.request('textDocument/codeAction',{'textDocument':{'uri':uri},'range':rng,'context':{'diagnostics':ds}}) or []
    return r
def norm(q): return tuple(re.sub(r'(::oo::Obj)\d+|0x[0-9a-f]{6,}','OBJ',x) if isinstance(x,str) else x for x in q)
def session(jobs):
    server,versions,names,lang=jobs; res=[]
    root=pathlib.Path(tempfile.mkdtemp())
    try:
        with T.LspSession(root,pathlib.Path(server),60) as s:
            for name in names:
                try: res+=one(s,root,name,versions,lang)
                except Exception as e: res.append(dict(kind='EXC',name=name,why=repr(e)[:1500])); break
    except Exception as e: res.append(dict(kind='EXC',name=names[0],why=repr(e)[:500]))
    finally: shutil.rmtree(root,ignore_errors=True)
    return res
def one(s,root,name,versions,lang):
    t=P[name]; out=[]; f=root/(re.sub(r'\W','_',name)+'.tcl'); f.write_bytes(t.encode())
    base={v:norm(run(t,v)) for v in versions}
    uri=s.open(f,lang); ds=diags(s,uri); seen={}
    whole={'start':{'line':0,'character':0},'end':pos(t,len(t))}
    reqs=[('all',whole)]+[('cur',{'start':pos(t,i),'end':pos(t,i)}) for i in cursors(t)]+[('sel',{'start':pos(t,a),'end':pos(t,b)}) for a,b in selections(t)]
    if os.environ.get('ONLY'): reqs=[r for r in reqs if r[0] in os.environ['ONLY'].split(',')]
    fixes=[]
    for how,rng in reqs:
        for a in actions(s,uri,rng,ds):
            title=a['title']; kind=re.sub(r"'[^']*'|\[[^]]*\]|`[^`]*`|\$\S+|\d+",'~',title)
            if a.get('disabled'): out.append(dict(kind='refused',name=name,title=title,how=how,why=a['disabled']['reason'])); continue
            if not a.get('edit'):
                if 'data' in a: a=s.request('codeAction/resolve',a)
                if not a.get('edit'): out.append(dict(kind='noedit',name=name,title=title,how=how)); continue
            key=json.dumps(a['edit'],sort_keys=True)
            if key in seen: continue
            seen[key]=1
            es=a['edit'].get('changes',{}).get(uri) or [e for c in a['edit'].get('documentChanges',[]) for e in c.get('edits',[])]
            if how=='all': fixes.append((a,es))
            try: after=T.apply_document_edit(t,uri,s.encoding,a['edit'])
            except Exception as e: out.append(dict(kind='BADEDIT',name=name,title=title,how=how,why=repr(e)[:200])); continue
            out.append(judge(name,title,how,codes_at(ds,es[0]['range']) if es else [],after,base,versions,rng,t))
    # quick fixes together: in document order, dropping those which overlap
    if len(fixes)>1:
        g=lambda e:(e['range']['start']['line'],e['range']['start']['character'],e['range']['end']['line'],e['range']['end']['character'])
        took=[];ed=[]
        for a,es in fixes:
            if a.get('kind','').startswith('quickfix') and all(g(x)[2:]<g(y)[:2] or g(y)[2:]<g(x)[:2] for x in es for y in ed): ed+=es; took.append(a['title'])
        if len(took)>1:
            try: out.append(judge(name,'TOGETHER: '+' | '.join(took),'together',[],T.apply_document_edit(t,uri,s.encoding,{'changes':{uri:ed}}),base,versions,None,t))
            except Exception as e: out.append(dict(kind='BADEDIT',name=name,title='TOGETHER',how='together',why=repr(e)[:200]))
    r=s.request('workspace/executeCommand',{'command':'tcl-lsp.fixAllSafeIssues','arguments':[uri]})
    if isinstance(r,dict):
        after=r.get('source',t)
        if after!=t: out.append(judge(name,'FIXALL '+','.join(sorted({x.get('code','')for x in r.get('applied',[])})),'fixall',[],after,base,versions,None,t))
    s.client.send_notification('textDocument/didClose',{'textDocument':{'uri':uri}}); f.unlink()
    return out
def judge(name,title,how,codes,after,base,versions,rng,t):
    bad=[]
    for v in versions:
        got=norm(run(after,v))
        if got!=base[v]: bad.append((v,base[v][1][-160:],got[1][-160:],got[2][-100:]))
    return dict(kind='CHANGED' if bad else 'same',name=name,title=title,how=how,codes=codes,bad=bad,after=after if bad else None,rng=rng)
def main():
    server,versions=sys.argv[1],sys.argv[2].split(','); importlib.import_module(sys.argv[3])
    want=re.compile(sys.argv[4] if len(sys.argv)>4 else '')
    lang=os.environ.get('LANG_ID','tcl8.6')
    names=[n for n in P if want.search(n)]; J=int(os.environ.get('J','4')); size=max(1,min(40,len(names)//J+1))
    total=collections.Counter(); out=open(os.environ.get('OUT','/tmp/qf/out.jsonl'),'w')
    with ThreadPoolExecutor(J) as pool:
        for res in pool.map(session,[(server,versions,names[i:i+size],lang) for i in range(0,len(names),size)]):
            for r in res:
                k=re.sub(r"'[^']*'|\[[^]]*\]|`[^`]*`|\$\S+|\d+",'~',r.get('title','')) if r.get('how') not in('together','fixall') else r['title'][:8]
                total[(k,r['kind'])]+=1; out.write(json.dumps(r,ensure_ascii=False)+'\n')
    out.close()
    print(len(names),'programs')
    for (k,kind),n in sorted(total.items()): print(f'{n:6} {kind:8} {k[:110]}')
if __name__=='__main__':
    sys.modules['qlib']=sys.modules['__main__']; main()
