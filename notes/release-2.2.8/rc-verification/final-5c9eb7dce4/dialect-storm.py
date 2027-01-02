# can.py NEW,OLD ROUNDS SEED: cancelled dialect commands and index rebuilds amid edits; references, rename, hover must answer and the last dialect must hold
import sys,random,time,tempfile,os,shutil,collections
sys.path.insert(0,'/tmp/steward-sets/run/wlsp');import lsp
NJ=int(sys.argv[4]);FULL=1+2*NJ
def again(z,f,t):
    o=[]
    for w in(0,1,5):
        time.sleep(w);e=z.rq('textDocument/references',{'textDocument':{'uri':z.u(f)},'position':lsp.pos(t,6),'context':{'includeDeclaration':True}},60);o.append(len(e) if isinstance(e,list) else str(e)[:60])
    return o
for b in sys.argv[1].split(','):
    C=collections.Counter();W=[];LOG=[]
    for s in range(int(sys.argv[2])):
        r=random.Random(int(sys.argv[3])*1000+s);d=tempfile.mkdtemp(prefix='steward-can-')
        T={f'f{i}.tcl':f'proc work{i} {{a}} {{return $a}}\n'+''.join(f'proc h{i}_{j} {{x}} {{\n    set y [work{i} $x]\n    foreach k {{1 2 3}} {{incr y [string length $k]}}\n    return [work{(i+1)%10} $y]\n}}\n' for j in range(NJ)) for i in range(10)}
        for f,t in T.items():open(d+'/'+f,'w').write(t)
        z=lsp.S(b,d)
        for f,t in T.items():z.open(f,t)
        z.settle('f9.tcl',120);last=None;bad=None
        for k in range(8):
            kk=k;hist=[]
            for _ in range(r.randint(1,3)):
                c=r.choice(['setSessionDialectOverride','setDialect','setDocumentDialectOverride','rebuildWorkspaceIndex']);v=r.choice(['tcl8.6','tcl9.0','tcl8.5','f5-irules']);f=r.choice(list(T))
                a={'setDocumentDialectOverride':[z.u(f),r.choice([v,None])],'rebuildWorkspaceIndex':[],'setSessionDialectOverride':[r.choice([v,v,None])]}.get(c,[v])
                hist.append((c,a[-1] if a else None));z.n+=1;i=z.n;z.w({'jsonrpc':'2.0','id':i,'method':'workspace/executeCommand','params':{'command':'tcl-lsp.'+c,'arguments':a}})
                if r.random()<.5:T[f]+='# e\n';z.change(f,T[f])
                time.sleep(r.choice([0,0,.002,.01,.05,.2]))
                if r.random()<.85:z.nt('$/cancelRequest',{'id':i})
                else:C['not cancelled']+=1
            f=r.choice(list(T));n=int(f[1]);t=T[f]
            for m,p in r.sample([('references',{'context':{'includeDeclaration':True}}),('rename',{'newName':'fresh'}),('hover',{})],3):
                a=time.time();e=z.rq('textDocument/'+m,{'textDocument':{'uri':z.u(f)},'position':lsp.pos(t,6),**p},60);w=time.time()-a
                if e and 'timeout' in e or e and 'dead' in e:C[m+' NO ANSWER']+=1;bad=m
                elif m=='references':k=len(e) if isinstance(e,list) else str(e)[:80];C['references',k]+=1;W.append(w);k!=FULL and LOG.append((s,kk,m,k,f,list(hist),again(z,f,t)))
                elif m=='rename':
                    ch=(e or {}).get('changes') or {}
                    nn=sum(map(len,ch.values())) if ch else sum(len(x.get('edits',[])) for x in (e or {}).get('documentChanges') or [])
                    C['rename',str(e)[:90] if e and 'error' in e else nn]+=1;W.append(w)
                    if nn!=FULL and not(e and 'error' in e):LOG.append((s,kk,m,nn,f,list(hist),again(z,f,t)))
                else:C['hover',bool(e)]+=1
                if bad:break
            if bad:break
        C['storm '+('HUNG' if bad else 'ok')]+=1
        if not bad and not z.dead:
            z.rq('workspace/executeCommand',{'command':'tcl-lsp.setSessionDialectOverride','arguments':['tcl8.5']},60)
            C['last dialect right',"lmap" in str(z.rq('textDocument/hover',{'textDocument':{'uri':z.u('f0.tcl')},'position':{'line':0,'character':1}},60)) or 'n/a']+=1
        if z.dead:C['DEAD']+=1
        z.close();shutil.rmtree(d)
    print(b,'slowest',round(max(W or [0]),1))
    for k in sorted(C,key=str):print('  ',k,C[k])
    for x in LOG[:25]:print('   LOG',x)
    sys.stdout.flush()
print('CANEND')
