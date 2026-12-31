"""Answers after edits: a server that has seen every edit against a freshly started one on the same files.
python3 p.py SERVER 8.6    SEED N (folders) STEPS J ONLY=seed,seed
Each step changes, creates or deletes a file (typed in the editor, or on disk with didChangeWatchedFiles), then asks rename, references and
definition at random names, and the published diagnostics of the open files. DIFF: the two servers disagree (two refusals with other reasons only count as 'other reason'). CLOSE=1: files are also closed without saving. EARLY=1 (or only): two renames are also asked right after the edit; EARLY: that answer differs from the one after the server came to rest. Compare the DIFF lines of two builds: same seeds, same questions."""
import sys,os,re,random,pathlib,tempfile,shutil,collections,time,json
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
S,V=sys.argv[1:3];SEED=int(os.environ.get('SEED','1'));N=int(os.environ.get('N','8'));STEPS=int(os.environ.get('STEPS','10'))
F=['a.tcl','b.tcl','c.tcl','lib/helper.tcl','lib/tools.tcl','lib/pkgIndex.tcl'];WORDS=['work','run','C','lib','cnt','M']
def src(g):return f'source [file join [file dirname [info script]] {g}]'
def chunk(R,f):
    up='' if f.startswith('lib') else 'lib/'
    if f.endswith('pkgIndex.tcl'):return R.choice(['package ifneeded lib 1.0 [list source [file join $dir helper.tcl]]','package ifneeded lib 1.0 [list source [file join $dir tools.tcl]]','package ifneeded tools 1.0 [list source [file join $dir tools.tcl]]'])
    lib=['namespace eval lib {namespace export work\nproc work {x} {return $x}}','namespace eval lib {proc work {x y} {return $x$y}}','namespace eval lib {namespace export *\nvariable cnt 0\nproc run {} {variable cnt; incr cnt}}','proc work {x} {return $x}','proc work {x y} {return $y}','oo::class create C {method run {} {return 1}}','oo::class create C {method run {x} {return $x}\nmethod work {} {my run 1}}','oo::define C method work {} {return 2}','oo::class create M {method run {} {next}}','oo::define C mixin M','package provide lib 1.0','package provide tools 1.0','rename work w2','interp alias {} aw {} work','set cnt 1','proc unknown args {return}','namespace eval lib {rename work old}']
    use=['work 1','puts [work 1]','lib::work 1','lib::work 1 2','lib::run','namespace import lib::work','namespace import lib::*','namespace import -force lib::*','[C new] run','set o [C new]\n$o work','$o nope','puts $cnt','incr cnt','set cnt 2\nputs $cnt','set n work\n$n 1','eval work 1','foreach w {work run} {$w 1}','package require lib','package require tools','oo::class create D {superclass C}\n[D new] run','namespace path lib','unset cnt','puts $lib::cnt','namespace eval lib {work 1}','set p helper.tcl\nsource lib/$p',f'if {{$argc}} {{{src(up+"tools.tcl")}}}']
    sr=[src(up+'helper.tcl'),src(up+'helper.tcl'),src(up+'tools.tcl'),src('../a.tcl' if up=='' else 'b.tcl'),src('../b.tcl' if up=='' else 'c.tcl')]
    r=R.random();return R.choice(sr if r<.28 else lib if (r<.55 or f.startswith('lib') and r<.85) else use)
def make(R,f):return [chunk(R,f) for _ in range(R.randint(1,2) if 'pkgIndex' in f else R.randint(2,6))]
SEP='\n';CL=os.environ.get('CLOSE');parse=lambda t:[t[:-1]]
txt=lambda c:'\n'.join(c)+'\n'
def settle(s,opened,limit=25):
    end=time.time()+limit;n=-1;q=time.time()
    while time.time()<end:
        p=len(s.client.diagnostic_publications())
        if p!=n:n=p;q=time.time()
        elif time.time()-q>.45 and s.client.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=20) and len(s.client.diagnostic_publications())==n:break
        time.sleep(.05)
    else:raise AssertionError('no rest')
    o={}
    for u in opened:
        p=s.client.diagnostic_publications(u);o[u]=sorted((d['range']['start']['line'],d['range']['start']['character'],str(d.get('code')),d['message']) for d in p[-1]['diagnostics']) if p else None
    return o
def ask(s,m,q):
    try:r=s.client.send_request(m,q,timeout=60)
    except RuntimeError as e:return 'error '+str(e)
    if m.endswith('rename'):
        r=r or {};L=[(u,e['range']['start']['line'],e['range']['start']['character'],e['newText']) for u,x in(r.get('changes') or {}).items() for e in x]+[(x['textDocument']['uri'],e['range']['start']['line'],e['range']['start']['character'],e['newText']) for x in r.get('documentChanges') or [] if 'edits' in x for e in x['edits']]
    else:L=[(x.get('uri') or x.get('targetUri'),(x.get('range') or x.get('targetSelectionRange'))['start']['line'],(x.get('range') or x.get('targetSelectionRange'))['start']['character']) for x in(r if isinstance(r,list) else [r] if r else [])]
    return sorted(set(L))
def answers(s,root,state,opened,pos):
    d=settle(s,[(root/f).as_uri() for f in opened]);o={}
    for f,l,c,w in pos:
        q={'textDocument':{'uri':(root/f).as_uri()},'position':{'line':l,'character':c}}
        for m,x in(('rename',{'newName':'zfresh'}),('references',{'context':{'includeDeclaration':True}}),('definition',{})):o[f'{m} {w} {f}:{l+1}:{c+1}']=ask(s,'textDocument/'+m,{**q,**x})
    for u,v in d.items():o['diag '+u.split('/',3)[-1].replace(str(root)[1:]+'/','')]=v
    return json.loads(json.dumps(o).replace(str(root),'ROOT'))
def folder(seed):
    R=random.Random(seed);base=pathlib.Path(tempfile.mkdtemp(prefix='wsync')).resolve();live=base/'live';disk={};log=[];C=collections.Counter()
    state={f:make(R,f) for f in F if R.random()<.85 or f=='a.tcl'}
    def put(root,f,t):(root/f).parent.mkdir(parents=True,exist_ok=True);(root/f).write_text(t)
    for f in state:disk[f]=txt(state[f]);put(live,f,disk[f])
    ver=collections.Counter();opened=[]
    try:
        with T.LspSession(live,pathlib.Path(S),60) as s:
            nt=s.client.send_notification
            def op(f):nt('textDocument/didOpen',{'textDocument':{'uri':(live/f).as_uri(),'languageId':'tcl'+V,'version':1,'text':txt(state[f])}});ver[f]=1;opened.append(f)
            for f in R.sample([f for f in state if 'pkgIndex' not in f],min(2,len([f for f in state if 'pkgIndex' not in f]))):op(f)
            for step in range(STEPS):
                k=R.random();f=R.choice(F);w=lambda t:nt('workspace/didChangeWatchedFiles',{'changes':[{'uri':(live/f).as_uri(),'type':t}]})
                if step:
                    if CL and f in opened and k>.8:
                        nt('textDocument/didClose',{'textDocument':{'uri':(live/f).as_uri()}});opened.remove(f);state[f]=parse(disk[f]);a='dropclose'
                    elif f not in state:state[f]=make(R,f);disk[f]=txt(state[f]);put(live,f,disk[f]);w(1);a='create'
                    elif f in opened and k<.12:
                        disk[f]=txt(state[f]);put(live,f,disk[f]);nt('textDocument/didSave',{'textDocument':{'uri':(live/f).as_uri()}});w(2);nt('textDocument/didClose',{'textDocument':{'uri':(live/f).as_uri()}});opened.remove(f);a='saveclose'
                    elif f not in opened and k<.15 and f!='a.tcl':del state[f];del disk[f];(live/f).unlink();w(3);a='delete'
                    elif f not in opened and k<.35 and 'pkgIndex' not in f:op(f);a='open'
                    else:
                        c=state[f];i=R.randrange(len(c)+1);z=R.random()
                        if i==len(c) or z<.3:c.insert(i,chunk(R,f));a='add'
                        elif z<.55 and len(c)>1:c.pop(i);a='remove'
                        else:c[i]=chunk(R,f);a='replace'
                        if f in opened:ver[f]+=1;nt('textDocument/didChange',{'textDocument':{'uri':(live/f).as_uri(),'version':ver[f]},'contentChanges':[{'text':txt(c)}]});a+=' typed'
                        else:disk[f]=txt(c);put(live,f,disk[f]);w(2);a+=' disk'
                    log.append(a+' '+f)
                P=[(f,t.count('\n',0,m.start()),m.start()-(t.rfind('\n',0,m.start())+1),m[0]) for f in state for t in [txt(state[f])] for m in re.finditer(r'(?<![\w$])\$?\b('+'|'.join(WORDS)+r')\b',t)]
                pos=[(f,l,c+w.startswith('$'),w) for f,l,c,w in R.sample(P,min(5,len(P)))]
                E={}
                if os.environ.get('EARLY'):
                    for f,l,c,w_ in pos[:2]:E[f'rename {w_} {f}:{l+1}:{c+1}']=json.loads(json.dumps(ask(s,'textDocument/rename',{'textDocument':{'uri':(live/f).as_uri()},'position':{'line':l,'character':c},'newName':'zfresh'})).replace(str(live),'ROOT'))
                A=answers(s,live,state,opened,pos)
                for q in E:
                    C['asked early']+=1
                    if E[q]!=A[q] and not str(E[q])[:6]==str(A[q])[:6]=='error ':C['EARLY']+=1;print('EARLY',seed,'step',step,log[-1:],q,'\n   at once',str(E[q])[:300],'\n   later  ',str(A[q])[:300],flush=True)
                if os.environ.get('EARLY')=='only':continue
                fr=base/f'f{step}'
                for g,t in disk.items():put(fr,g,t)
                with T.LspSession(fr,pathlib.Path(S),60) as n:
                    for g in opened:n.client.send_notification('textDocument/didOpen',{'textDocument':{'uri':(fr/g).as_uri(),'languageId':'tcl'+V,'version':1,'text':txt(state[g])}})
                    B=answers(n,fr,state,opened,pos)
                for q in A:
                    C['asked '+q.split()[0]]+=1
                    if str(A[q])[:6]==str(B[q])[:6]=='error ' and A[q]!=B[q]:C['other reason']+=1;continue
                    if A[q]!=B[q]:
                        C['DIFF '+q.split()[0]]+=1;C['folders']|=0
                        print('DIFF',seed,'step',step,log[-1:],q,'\n   live ',str(A[q])[:700],'\n   fresh',str(B[q])[:700],flush=True)
                        if os.environ.get('DUMP'):shutil.copytree(fr,f"{os.environ['DUMP']}/{seed}-{step}",dirs_exist_ok=True)
                shutil.rmtree(fr)
    except Exception as e:C['ERR '+type(e).__name__]+=1;print('ERR',seed,log[-2:],str(e)[:300],flush=True)
    finally:shutil.rmtree(base,ignore_errors=True)
    return C
if __name__=='__main__':
    K=[int(x) for x in os.environ['ONLY'].split(',')] if os.environ.get('ONLY') else [SEED*1000+i for i in range(N)];t=collections.Counter()
    with ThreadPoolExecutor(int(os.environ.get('J','2'))) as e:
        for c in e.map(folder,K):t.update(c)
    print('TOTAL',len(K),'folders',dict(sorted(t.items())))
