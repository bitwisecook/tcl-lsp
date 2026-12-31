"""Does the editor answer while a slow rename runs, and does cancelling stop it?  python3 block.py BUILD [LIM]   Run it alone.
Sends rename of ::csv::join in all of Tcllib without waiting, then hover, completion and an edit with completion every few seconds; after 60 s $/cancelRequest."""
import sys,time,pathlib,re,json,threading,os
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
b=sys.argv[1];LIM=int(sys.argv[2]) if len(sys.argv)>2 else 60;root=pathlib.Path(os.environ.get('ROOT','/tmp/steward/tcllib-src')).resolve();FN=os.environ.get('FILE','modules/csv/csv.tcl');PAT=os.environ.get('PAT',r'proc ::csv::(join) ')
def cpu(p):
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split();return(int(f[11])+int(f[12]))/100
with T.LspSession(root,pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),400) as s:
    while not s.client.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=60):time.sleep(1)
    f=root/FN;t=f.read_text();u=s.open(f,'tcl8.6');o=root/'modules/counter/counter.tcl';uo=s.open(o,'tcl8.6');to=o.read_text();m=re.search(PAT,t);l=t.count('\n',0,m.start(1));c=m.start(1)-(t.rfind('\n',0,m.start(1))+1)
    time.sleep(3)
    def q(n,uri,line,ch,lim=40):
        a=time.time()
        try:s.client.send_request('textDocument/'+n,{'textDocument':{'uri':uri},'position':{'line':line,'character':ch}},timeout=lim);return f'{n} {time.time()-a:.2f}'
        except TimeoutError:return f'{n} NONE in {lim}'
        except RuntimeError as e:return f'{n} {time.time()-a:.2f} error {str(e)[:50]}'
    print('==',b,'before:',q('hover',u,l,c),q('completion',u,l,c+2),flush=True);P=s.client.process.pid
    r={};t0=time.time()
    def ren():
        try:x=s.client.send_request('textDocument/rename',{'textDocument':{'uri':u},'position':{'line':l,'character':c},'newName':'zfresh'},timeout=LIM*8);r['a']=f"edits {sum(len(v) for v in((x or {}).get('changes') or {}).values()) or len((x or {}).get('documentChanges') or [])}"
        except TimeoutError:r['a']='no answer'
        except RuntimeError as e:r['a']='error '+str(e)[:160]
        r['t']=time.time()-t0
    import itertools
    before=set();orig=s.client._send;ids=[]
    def spy(d,*a,**k):
        if d.get('method')=='textDocument/rename':ids.append(d['id'])
        return orig(d,*a,**k)
    s.client._send=spy;th=threading.Thread(target=ren,daemon=True);th.start();time.sleep(2);v=1
    while time.time()-t0<LIM and th.is_alive():
        k=[q('hover',u,l,c),q('completion',u,l,c+2),q('hover',uo,l,c)]
        if time.time()-t0>LIM/2:
            v+=1;p={'line':to.count('\n'),'character':0};s.client.send_notification('textDocument/didChange',{'textDocument':{'uri':uo,'version':v},'contentChanges':[{'range':{'start':p,'end':p},'text':'\n'}]});k.append('after an edit: '+q('completion',uo,0,0))
        print(f'  at {time.time()-t0:5.0f} s:',', '.join(k),flush=True);time.sleep(5)
    if th.is_alive():
        s.client.send_notification('$/cancelRequest',{'id':ids[0]});a=time.time();th.join(60);print(f"  cancelled at {a-t0:.0f} s, rename: {r.get('a','still no answer')} after {time.time()-a:.1f} s",flush=True);x=cpu(P);time.sleep(5);y=cpu(P);print(f'  processor time in the 5 s after that: {y-x:.1f} s',flush=True)
        if y-x>2:
            time.sleep(30);x=cpu(P);time.sleep(5);print(f'  and 35 s later: {cpu(P)-x:.1f} s',flush=True)
    else:print('  rename finished',r,flush=True)
    print('  after:',q('hover',u,l,c),flush=True)
