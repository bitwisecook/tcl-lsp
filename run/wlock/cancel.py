"""cancel: a command that reloads the packs is cancelled while its database write waits for readers; is the new pack in force everywhere afterwards? (#2546)
python3 cancel.py SERVER ROUNDS   (index persistence on, so rebuildWorkspaceIndex reads the packs; no file event is sent)"""
import os,sys,time,random
os.environ.update(FILES=os.environ.get('FILES','25'),PERSIST='1',XDG_CACHE_HOME=f'/tmp/r/xdg{os.getpid()}');A=sys.argv[:];sys.argv=[A[0],A[1],os.environ.get('SEED','5'),'0']
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'storm.py')).read().split("for f in F[:N]:OPEN.add(f)")[0];src=src.replace("elif m.get('method')=='textDocument/publish","elif m.get('method')=='window/logMessage':s.logs.append((time.time(),m['params']['message']))\n            elif m.get('method')=='textDocument/publish").replace('s.nd=0;','s.nd=0;s.logs=[];');exec(src);stop[0]=1
def rest(z):
    a=time.time();n=-1;q=a
    while time.time()-a<120:
        if z.nd!=n:n=z.nd;q=time.time()
        elif time.time()-q>2 and (z.cmd('workspaceDiagnosticsIdle') or {}).get('result') and z.nd==n:break
        time.sleep(.1)
f0=W/'probe.tcl';T[f0]='churnnoop0 1 2 3\nchurnnoop1 1 2 3\nchurnnoop2 1 2 3\n';f0.write_text(T[f0]);V[f0]=1;opn(s,f0,T[f0]);G=F[:N]
for f in G:V[f]=1;opn(s,f,T[f])
time.sleep(2);print('persist',(s.cmd('indexStatus') or {}).get('result'));rest(s)
unk=lambda:sorted('noop%d '%d['range']['start']['line']+str(d.get('code'))+' '+d['message'][:60] for d in s.diag.get(U(f0),{}).get('diagnostics',[]) if d['range']['start']['line']<3 and d.get('code')=='W123')
print('start',unk());bad=0;R=random.Random(7);TT=[];done=[0,0];ST=collections.Counter()
for i in range(int(A[2])):
    k=i%3;PK.write_text(f'speclib churn 1.0 {{\n\ncommand churnnoop{k} {{\n    dialects tcl8.6+\n    arity 1\n}}\n\n}}\n# {i}\n')
    for f in R.sample(G,8):edit(f)
    w=sorted(TT)[len(TT)//2]*R.uniform(.6,1.05) if len(TT)>3 and i%8 else 30;time.sleep(.05);b0=time.time();j,q=s.send('workspace/executeCommand',{'command':'tcl-lsp.rebuildWorkspaceIndex','arguments':[]});
    e=b0+w
    while time.time()<e and q.empty():time.sleep(.001)
    s.note('$/cancelRequest',{'id':j});r=q.get(timeout=120);done['result' in r]+=1;lg=[t for t,m in s.logs if t>b0 and m.startswith('SpecTcl:')];TT+=[lg[0]-b0] if lg and w==30 else []
    if not os.environ.get('NOEDIT'):V[f0]+=1;T[f0]+='# x\n';s.note('textDocument/didChange',{'textDocument':{'uri':U(f0),'version':V[f0]},'contentChanges':[{'text':T[f0]}]})
    rest(s);u1=unk()
    want={f'noop{x}' for x in range(3) if x!=k};have={m[m.index('noop'):][:5] for m in u1};old={f'noop{x}' for x in range(3) if x!=(i-1)%3}
    hv=s.req('textDocument/completion',{'textDocument':{'uri':U(f0)},'position':{'line':0,'character':8}});c={x for x in('noop0','noop1','noop2') if x in json.dumps([(t.get('label'),t.get('detail')) for t in ((hv.get('result') or {}) if isinstance(hv.get('result'),dict) else {'items':hv.get('result') or []}).get('items',[])])}
    state='new' if have==want else 'old' if have==old else 'mixed'
    ST[state,'finished' if 'result' in r else 'reported' if lg else 'cancelled, packs reloaded' if [1 for t,m in s.logs if t>b0 and m.startswith('SpecTcl:')] else 'cancelled, packs not reloaded']+=1
    if state!='new' and (i%4==0 or state=='mixed'):
        s.cmd('rebuildWorkspaceIndex');rest(s);u2={m[m.index('noop'):][:5] for m in unk()};st2='repaired' if u2==want else 'STILL WRONG';bad+=st2!='repaired';print(f'round {i} wait {w}: {state} after the cancel, {st2} after a complete rebuild',sorted(have),sorted(u2),'want',sorted(want),flush=True)
print(dict(ST),'reload takes',[round(x,2) for x in TT]);print('cancelled',done[0],'finished',done[1],'lasting faults',bad);s.p.kill();shutil.rmtree(W)
