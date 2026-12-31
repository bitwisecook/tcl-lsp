"""Ask for every rename of a set in TIMES fresh servers and compare the answers. A difference is a fault: the check depends on hash order.
python3 same.py SET.py SERVER 8.6 [regex]   TIMES=3, PART=i/n, J, SEED and N for the random sets."""
import sys,os,re,pathlib,runpy,tempfile,shutil,collections
from concurrent.futures import ThreadPoolExecutor
W='/mnt/project-files/release-2.2.8';S=sys.argv.pop(1);sys.path[:0]=[W+'/woren',str(pathlib.Path(S).resolve().parent)]
import renlib as L,tcl_probe as T
def ask(job):
    name,server,ver=job;files,words,_=L.P[name];root=pathlib.Path(tempfile.mkdtemp());out={}
    try:
        for f,t in files.items():(root/f).write_text(t)
        with T.LspSession(root,pathlib.Path(server),60) as s:
            for f,t in files.items():
                uri=s.open(root/f,'tcl'+ver)
                for w in words:
                    for m in re.finditer(rf'(?<![\w-]){re.escape(w)}(?![\w-])',t):
                        l=t.count('\n',0,m.start());c=m.start()-(t.rfind('\n',0,m.start())+1)
                        for label,new in L.NEW[0](files,w):
                            r=T.op_rename(s,uri,{'line0':l,'col0':c},new)
                            out[f,l+1,c+1,w,new]=('refused',r['error'].replace(str(root),'DIR')) if r.get('error') else ('edits',tuple(sorted((e['file'].split('/')[-1],e['line0'],e['col0'],e['end_col0'],e['new_text']) for e in r['locations'])))
    except Exception as e:out['EXC']=('EXC',repr(e)[:200])
    finally:shutil.rmtree(root,ignore_errors=True)
    return out
def main():
    server,ver=sys.argv[1],sys.argv[2].split(',')[-1];want=re.compile(sys.argv[3] if len(sys.argv)>3 else '');n=int(os.environ.get('TIMES','3'))
    names=[x for x,(_,_,nine) in L.P.items() if want.search(x) and not(nine and ver=='8.6')];c=collections.Counter()
    with ThreadPoolExecutor(int(os.environ.get('J','1'))) as e:R=list(e.map(ask,[(x,server,ver) for x in names for _ in range(n)]))
    for i,x in enumerate(names):
        a=R[i*n:i*n+n]
        for k in dict.fromkeys(k for r in a for k in r):
            v=[r.get(k,('missing',)) for r in a];kinds={q[0] for q in v};c['asked']+=1
            if 'EXC' in kinds:c['EXC']+=1;print('EXC',x,v[0])
            elif len(kinds)>1:c['DIFFERENT']+=1;print('DIFFERENT',x,k,[q[0] for q in v],next(q[1][:200] for q in v if q[0]=='refused') if 'refused' in kinds else '',flush=True)
            elif len(set(v))>1:c['other text' if kinds=={'refused'} else 'DIFFERENT']+=1;print('TEXT' if kinds=={'refused'} else 'DIFFERENT EDITS',x,k,*[str(q)[:160] for q in dict.fromkeys(v)],sep=' | ')
    print('SAME',len(names),'programs',n,'times',dict(c))
L.main=main
runpy.run_path(S,run_name='__main__')
