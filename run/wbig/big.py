"""Time of a rename in a big folder: python3 big.py tcllib|tests BUILD...   Run it alone on the machine. IDLE=1 waits until all diagnostics are done; LIM seconds for an answer; NAMES how many names.
Per name: prepareRename, rename (first), rename again (same text), rename after one typed character. Seconds; r = refused, eN = N edits."""
import sys,re,time,pathlib,os
LIM=int(os.environ.get('LIM','150'))
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
W={'tcllib':('/tmp/steward/tcllib-src','tcl8.6',[('modules/counter/counter.tcl',r'proc ::counter::(histHtmlDisplayRow)',0),('modules/csv/csv.tcl',r'proc ::csv::(joinmatrix)',0),('modules/csv/csv.tcl',r'proc ::csv::(join) ',0),('modules/csv/csv.tcl',r'proc ::csv::\w+ \{(\w+)',0),('modules/struct/graph_tcl.tcl',r'proc ::struct::graph::(_append)',0),('modules/oauth/oauth.tcl',r'variable (\w+)',0),('modules/clay/clay.tcl',r'\n  method (\w+)',0)]),
'tests':('/home/user/tcl-lsp/tmp/tcl9.0.5/tests','tcl9.0',[('io.test',r'proc (contents)',0),('io.test',r'proc contents \{(file)\}',0),('oo.test',r'\n    method (\w+)',0),('clock.test',r'proc (\w+)',0),('http.test',r'\nset (\w+)',0)])}
root,V,L=W[sys.argv[1]]
if os.environ.get('NAME'):L=[tuple(os.environ['NAME'].split('|',1))+(0,)]  # NAME='file|pattern with one group'; NOPREP=1 leaves prepareRename out;root=str(pathlib.Path(root).resolve())
def tm(f):
    a=time.time()
    try:r=f()
    except RuntimeError as e:return time.time()-a,'r '+re.sub(r'\s+',' ',str(e))[:110]
    except TimeoutError:raise SystemExit(f'  no answer within {LIM} s: '+sys.argv[1]+' '+b+' '+f_)
    r=r or {};n=sum(len(x) for x in(r.get('changes') or {}).values())+sum(len(x.get('edits',())) for x in r.get('documentChanges') or []);return time.time()-a,f'e{n}'
for b in sys.argv[2:]:
    print('==',b,sys.argv[1],flush=True);t0=time.time()
    with T.LspSession(pathlib.Path(root),pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),400) as s:
        U={};print(f'  scan done after {time.time()-t0:.1f} s',flush=True)
        if os.environ.get('IDLE'):
            while not s.client.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=LIM):time.sleep(1)
            print(f'  idle after {time.time()-t0:.1f} s',flush=True)
        for f,p,_ in L[:int(os.environ.get('NAMES','9'))]:
            f_=f+' '+p
            t=pathlib.Path(root,f).read_text(errors='replace');m=re.search(p,t)
            if not m:print('  no match',f,p);continue
            if f not in U:
                a=time.time();U[f]=[s.open(pathlib.Path(root,f),V),1]
            u=U[f][0];l=t.count('\n',0,m.start(1));c=m.start(1)-(t.rfind('\n',0,m.start(1))+1);q={'textDocument':{'uri':u},'position':{'line':l,'character':c}};o=[]
            o.append((0,'') if os.environ.get('NOPREP') else tm(lambda:s.client.send_request('textDocument/prepareRename',q,timeout=LIM)));R=lambda:s.client.send_request('textDocument/rename',{**q,'newName':'zfresh'},timeout=LIM)
            o.append(tm(R));o.append(tm(R));U[f][1]+=1;e=t.count('\n');x=len(t)-(t.rfind('\n')+1)
            p0={'line':e,'character':x};s.client.send_notification('textDocument/didChange',{'textDocument':{'uri':u,'version':U[f][1]},'contentChanges':[{'range':{'start':p0,'end':p0},'text':' '}]})
            o.append(tm(R));print(f'  {f:30} {m[1]:14} prepare {o[0][0]:6.2f}  first {o[1][0]:6.2f}  again {o[2][0]:6.2f}  after typing {o[3][0]:6.2f}  {o[1][1]}'+('' if o[1][1]==o[2][1]==o[3][1] else f' | again: {o[2][1]} | after typing: {o[3][1]}'),flush=True)
