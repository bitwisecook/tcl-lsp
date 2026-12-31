# close, edit and references in quick succession: a hang or a wrong answer after an edit
import sys,os,time,tempfile,random,shutil
sys.path.insert(0,'/tmp/steward-sets/run/wlsp');import lsp
b=sys.argv[1];N=int(sys.argv[2]);H='package require tcltest\nnamespace import ::tcltest::*\n';NO='package require tcltest\n'
bad=hang=late=last=0;worst=0
for seed in range(N):
    R=random.Random(seed);d=tempfile.mkdtemp(prefix='steward-hang-');F={'library.tcl':'proc work {} {return 1}\n','tools.tcl':H}
    for i in range(12):F[f't{i}.test']='source tools.tcl\nsource library.tcl\ntest w-1 {} -body {\n    work\n}\n'
    for f,t in F.items():open(f'{d}/{f}','w').write(t)
    s=lsp.S(b,d);s.open('library.tcl',F['library.tcl']);s.settle('library.tcl',30)
    P={'textDocument':{'uri':s.u('library.tcl')},'position':{'line':0,'character':6},'context':{'includeDeclaration':True}}
    ask=lambda t=25:s.rq('textDocument/references',P,t)
    ask();s.open('tools.tcl',H);cur=H;isopen=True;log=[]
    for step in range(25):
        o=R.choice(['edit','edit','close','test','early'])
        if o=='edit' and isopen:cur=NO if cur==H else H;s.change('tools.tcl',cur)
        elif o=='close':
            if isopen:s.nt('textDocument/didClose',{'textDocument':{'uri':s.u('tools.tcl')}});isopen=False;cur=H
            else:s.open('tools.tcl',H);isopen=True;cur=H
        elif o=='test':
            f=f't{R.randrange(12)}.test';s.open(f,F[f]);s.nt('textDocument/didClose',{'textDocument':{'uri':s.u(f)}})
        elif o=='early':s.n+=1;s.w({'jsonrpc':'2.0','id':s.n,'method':'textDocument/references','params':P})
        log.append(o);t0=time.time();e=ask();w=time.time()-t0;worst=max(worst,w)
        if isinstance(e,dict):hang+=1;print('HANG',b,seed,step,log[-5:],e,flush=True);break
        n=len({x['uri'] for x in e or [] if '.test' in x['uri']});want=12 if cur==H else 0
        if n!=want:
            if not isopen:
                time.sleep(1.5);e=ask();n=len({x['uri'] for x in e or [] if '.test' in x['uri']})
                if n==want:late+=1;continue
            e2=[]
            for w in (0,.05,.3,1.5):
                time.sleep(w);x=ask();e2.append(len({y['uri'] for y in x or [] if '.test' in y['uri']}))
            if e2[-1]!=want:last+=1
            bad+=1;print(e2,'OLD',b,seed,step,log[-4:],'open' if isopen else 'closed',n,'want',want,flush=True) if bad<8 else 0
    s.close();shutil.rmtree(d)
print(b,'runs',N,'hang',hang,'old answers',bad,'lasting',last,'late after close',late,'slowest',round(worst,1),flush=True)
