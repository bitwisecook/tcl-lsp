"""Rename every name of generated programs through the language server, and run each result in Tcl.

A refused rename is right. A program that prints something else afterwards is a fault (BREAK). A group whose
name starts with `rt` builds names at run time, which no server can see; its faults are counted apart (RUNTIME).
"""
import sys,re,os,pathlib,subprocess,tempfile,collections,shutil
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.environ.get('PROBE','/home/user/tcl-lsp/.claude/skills/tcl-probe'))
P={}   # name: (files, names to rename, needs 9.0)
NEW=[None]   # new_names(files,word) of the set: (label, new name)
def add(name,text,words,nine=False):
    parts=re.split(r'^--- (\S+)\n',text,flags=re.M)
    files={'main.tcl':text} if len(parts)==1 else dict(zip(parts[1::2],parts[2::2]))
    assert name not in P,name
    P[name]=(files,words.split(),nine)

def run(files,version):
    with tempfile.TemporaryDirectory() as d:
        for f,t in files.items(): pathlib.Path(d,f).write_text(t)
        try: r=subprocess.run(['tclsh'+version,d+'/main.tcl'],capture_output=True,text=True,timeout=20,cwd=d)
        except subprocess.TimeoutExpired: return (99,'','timeout')
        norm=lambda s:re.sub(r'(::oo::Obj)\d+|(?<=ed at )[-\d]+ [:\d]+|(?<=an at )[-\d]+ [:\d]+','OBJ',s.replace(d,'DIR'))
        return (r.returncode,norm(r.stdout),norm(r.stderr).split('\n')[0])

def apply(files,edits):
    out={}
    for f,t in files.items():
        lines=t.split('\n')
        for e in sorted((e for e in edits if e['file'].split('/')[-1]==f),key=lambda e:(e['line0'],e['col0']),reverse=True):
            l=lines[e['line0']]; lines[e['line0']]=l[:e['col0']]+e['new_text']+l[e['end_col0']:]
        out[f]='\n'.join(lines)
    return out

def one(job):
    import tcl_probe as T
    name,versions,server=job; files,words,_=P[name]; res=[]
    base={v:run(files,v) for v in versions}
    versions=[v for v in versions if base[v][0]==0]
    if not versions: return name,[('BASE','','',next(iter(base.values()))[2],None)]
    root=pathlib.Path(tempfile.mkdtemp())
    for f,t in files.items(): (root/f).write_text(t)
    try:
        with T.LspSession(root,pathlib.Path(server),60) as s:
            seen=set()
            for f,t in files.items():
                uri=s.open(root/f,'tcl8.6' if versions==['8.6'] else 'tcl9.0')
                for word in words:
                    for m in re.finditer(rf'(?<![\w-]){re.escape(word)}(?![\w-])',t):
                        l=t.count('\n',0,m.start()); c=m.start()-(t.rfind('\n',0,m.start())+1)
                        for label,new in NEW[0](files,word):
                            at=f'{f}:{l+1}:{c+1}'
                            r=T.op_rename(s,uri,{'line0':l,'col0':c},new)
                            if r.get('error'): res.append(('refused',word,label,at,r['error'][:300])); continue
                            if not r['locations']: res.append(('none',word,label,at,None)); continue
                            key=(new,tuple(sorted((e['file'],e['line0'],e['col0'],e['end_col0'],e['new_text']) for e in r['locations'])))
                            if key in seen: continue
                            seen.add(key); after=apply(files,r['locations'])
                            bad=None
                            for v in versions:
                                got=run(after,v); same=lambda q,word=word:tuple(re.sub(rf'(?<!\w){re.escape(new)}(?!\w)',word,x) if isinstance(x,str) else x for x in q)
                                if all(same(got,w)!=same(base[v],w) for w in [word]+words): bad=(v,got[2][:110] or got[1][:80]); break
                            places=[f"{e['file'].split('/')[-1]}:{e['line0']+1}:{e['col0']+1}" for e in r['locations']]
                            res.append((('RUNTIME' if name.startswith('rt') else 'BREAK') if bad else 'ok',word,label+'='+new,at,(bad,places) if bad else None))
    except Exception as e: res.append(('EXC','','',repr(e)[:200],None))
    finally: shutil.rmtree(root,ignore_errors=True)
    return name,res

def main():
    server,versions=sys.argv[1],sys.argv[2].split(','); want=re.compile(sys.argv[3] if len(sys.argv)>3 else '')
    names=[n for n,(_,_,nine) in P.items() if want.search(n) and not (nine and versions==['8.6'])]
    total=collections.Counter()
    with ThreadPoolExecutor(int(os.environ.get('J','4'))) as pool:
        for name,res in pool.map(one,[(n,versions,server) for n in names]):
            for kind,word,label,at,more in res:
                total[kind]+=1
                if os.environ.get('ALL') and kind in('ok','refused','none'): print(kind,name,word,label,at,more,flush=True)
                if kind in('BREAK','EXC','BASE','RUNTIME'): print(kind,name,word,label,at,more,flush=True)
    print('TOTAL',len(names),'programs',dict(total))
