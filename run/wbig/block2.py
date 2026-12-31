"""Is the editor still answered while a slow rename runs?  python3 block2.py BUILD none|edit|cancel|only|two|first|idle SECONDS OUT
Rename of ::csv::join with all of Tcllib as the folder. Every second a hover and a completion (own threads, each waits for its answer), in `edit` also one typed
character per second in csv.tcl and the time to the diagnostics that follow; `only` is `edit` without any rename; `first` types one new procedure right before the rename; `cancel` sends $/cancelRequest after 10 s, writes the stacks 15 s later (OUT-c) and goes on until the CPU is quiet; `idle` only opens csv.tcl and asks nothing (control for `cancel`); `two` asks for a second rename (joinmatrix) after 10 s. Busy threads and CPU per 10 s.
EDIT=proc: the typed text is a new procedure that calls join, instead of a comment. A hover that waits over 10 s writes all thread stacks to OUT (gdb). NAME='file|pattern' another name, AT=seconds the time of the cancel, STACKS=s1,s2 stacks at these times (OUT-t)."""
import sys,time,pathlib,re,threading,os,subprocess
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
b,MODE,LIM,OUT=sys.argv[1],sys.argv[2],int(sys.argv[3]),sys.argv[4];root=pathlib.Path('/tmp/steward/tcllib-src').resolve()
def thr(p):
    o={}
    for t in os.listdir(f'/proc/{p}/task'):
        try:x=open(f'/proc/{p}/task/{t}/stat').read()
        except OSError:continue
        q=x.rsplit(')',1)[1].split();o[t]=((int(q[11])+int(q[12]))/100,x[x.index('(')+1:x.rindex(')')])
    return o
with T.LspSession(root,pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),400) as s:
    say=lambda *a:print(*a,flush=True);C=s.client
    while not C.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=60):time.sleep(1)
    FN,PT=os.environ.get('NAME','modules/csv/csv.tcl|proc ::csv::(join) ').split('|',1);f=root/FN;t=f.read_text();u=s.open(f,'tcl8.6');m=re.search(PT,t);l=t.count('\n',0,m.start(1));c=m.start(1)-(t.rfind('\n',0,m.start(1))+1);time.sleep(4);P=C.process.pid
    td={'textDocument':{'uri':u},'position':{'line':l,'character':c}};done=threading.Event();r={};L={'hover':[],'completion':[],'diagnostics':[]};now={};ids=[];orig=C._send;dumped=[]
    def spy(d,*a,**k):
        if d.get('method')=='textDocument/rename':ids.append(d['id'])
        return orig(d,*a,**k)
    C._send=spy
    def ren():
        try:x=C.send_request('textDocument/rename',{**td,'newName':'zfresh'},timeout=LIM+400);r['a']=f"{sum(len(q) for q in(x.get('changes') or {}).values())+sum(len(q.get('edits',())) for q in x.get('documentChanges') or [])} edits" if x else 'nothing'
        except TimeoutError:r['a']='no answer'
        except RuntimeError as e:r['a']='error '+str(e)[:200]
        r['t']=time.time()-t0;done.set()
    def ren2():
        a=time.time();m2=re.search(r'proc ::csv::(joinmatrix)',t);l2=t.count('\n',0,m2.start(1));q={'textDocument':{'uri':u},'position':{'line':l2,'character':m2.start(1)-(t.rfind('\n',0,m2.start(1))+1)},'newName':'zother'}
        try:y='edits' if C.send_request('textDocument/rename',q,timeout=LIM) else 'nothing'
        except TimeoutError:y='no answer'
        except RuntimeError as e:y='error '+str(e)[:200]
        say(f'  second rename: {y} after {time.time()-a:.1f} s')
    def loop(n):
        while not done.is_set() and time.time()-t0<LIM:
            a=now[n]=time.time()
            try:C.send_request('textDocument/'+n,td,timeout=LIM+60);x=time.time()-a
            except RuntimeError as e:x=time.time()-a;say('   ',n,'error',str(e)[:90])
            except TimeoutError:x=999
            now.pop(n);L[n].append((round(a-t0),x));time.sleep(max(0,1-x))
    def edits():
        v=1;ln=t.count('\n')
        while not done.is_set() and time.time()-t0<LIM:
            v+=1;n=len(C.diagnostic_publications(u));p={'line':ln,'character':0};a=time.time();C.send_notification('textDocument/didChange',{'textDocument':{'uri':u,'version':v},'contentChanges':[{'range':{'start':p,'end':p},'text':f'proc zz{v} {{}} {{return [join {{a b}}]}}\n' if os.environ.get('EDIT')=='proc' else '# '}]});ln+=os.environ.get('EDIT')=='proc'
            while time.time()-a<1:
                time.sleep(.02)
                if len(C.diagnostic_publications(u))>n:break
            x=len(C.diagnostic_publications(u))>n;L['diagnostics'].append((round(a-t0),time.time()-a if x else -1));time.sleep(max(0,1-(time.time()-a)))
    if MODE=='first':p={'line':t.count('\n'),'character':0};C.send_notification('textDocument/didChange',{'textDocument':{'uri':u,'version':2},'contentChanges':[{'range':{'start':p,'end':p},'text':'proc zz {} {return [join {a b}]}\n'}]})
    t0=time.time();T_=[threading.Thread(target=ren,daemon=True)]+[threading.Thread(target=loop,args=(n,),daemon=True) for n in('hover','completion')]+([threading.Thread(target=edits,daemon=True)] if MODE in('edit','only') else [])
    if MODE not in('only','idle'):T_[0].start()
    time.sleep(.2);[x.start() for x in T_[1:] if MODE!='idle'];quiet=0;SK=[float(x) for x in os.environ.get('STACKS','').split(',') if x];old=thr(P);last=t0;sent=0
    say('==',b,MODE)
    while time.time()-t0<LIM:
        time.sleep(1);z=time.time()
        w=max([z-x for n,x in list(now.items())]+[0])
        if w>10 and len(dumped)<2 and (not dumped or z-dumped[-1]>20):
            dumped.append(z);g=subprocess.run(['gdb','-p',str(P),'-batch','-ex','set pagination off','-ex','thread apply all bt 40'],capture_output=True,text=True,timeout=240);open(OUT.replace('.txt',f'-{len(dumped)}.txt'),'w').write(g.stdout+g.stderr);say(f'  {list(now)} waits {w:.0f} s at {z-t0:.0f} s, stacks in {OUT}')
        if MODE=='cancel' and not sent and z-t0>float(os.environ.get('AT','10')):C.send_notification('$/cancelRequest',{'id':ids[0]});sent=z-t0;say(f'  cancelled at {sent:.0f} s')
        if MODE=='two' and not sent and z-t0>10:sent=z-t0;threading.Thread(target=ren2,daemon=True).start();say(f'  second rename asked at {sent:.0f} s')
        if MODE=='cancel' and sent and z-t0>sent+15 and not dumped:dumped.append(z);g=subprocess.run(['gdb','-p',str(P),'-batch','-ex','set pagination off','-ex','thread apply all bt 40'],capture_output=True,text=True,timeout=240);open(OUT.replace('.txt','-c.txt'),'w').write(g.stdout)
        for q in [q for q in SK if z-t0>q]:SK.remove(q);g=subprocess.run(['gdb','-p',str(P),'-batch','-ex','set pagination off','-ex','thread apply all bt 45'],capture_output=True,text=True,timeout=240);open(OUT.replace('.txt',f'-t{q:.0f}.txt'),'w').write(g.stdout)
        if z-last>=10:
            n=thr(P);d=sorted(((v[0]-old.get(k,(0,))[0])/(z-last),v[1]) for k,v in n.items());busy=[(round(x*100),q) for x,q in d if x>.2];rss=int(re.search(r'VmRSS:\s+(\d+)',open(f'/proc/{P}/status').read())[1])/1048576;say(f'  {z-t0:4.0f} s {rss:.1f} GB cpu {sum(x for x,_ in d)*100:.0f}% busy {len(busy)} {busy[-4:]} | waiting now {[(k,round(z-x)) for k,x in list(now.items())]}');cpu=sum(x for x,_ in d);quiet=quiet+1 if cpu<.05 else 0;old=n;last=z
        if last==z and rss>9:say('  STOPPED by me: over 9 GB');break
        if MODE=='idle' and quiet>1:break
        if done.is_set() and (MODE not in('cancel','two','edit') or z-t0>45 and MODE!='cancel' or quiet>1):break
    say('  rename:',r or f'no answer after {time.time()-t0:.0f} s')
    for n,x in L.items():
        if x:
            y=sorted(q for _,q in x if q>=0);say(f'  {n}: {len(x)} asked, {len(y)} answered, median {y[len(y)//2] if y else -1:.2f} s, longest {max(y) if y else -1:.1f} s, over 3 s {sum(q>3 for q in y)}'+(f', superseded or late {sum(q<0 for _,q in x)}' if n=='diagnostics' else ''))
    say('  still waiting:',[(k,round(time.time()-x)) for k,x in list(now.items())]);C.process.kill()
os._exit(0)
