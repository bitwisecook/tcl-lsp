"""incr.py SERVER SEED ROUNDS: one file, a burst of random edits, then its warnings against those of the same text opened anew (pull diagnostics, no load, no cancels)"""
import sys,os
A=sys.argv[:];os.environ.update(FILES='1',END='compare');sys.argv=[A[0],A[1],A[2],'0']
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'storm.py')).read().split("for f in F[:N]:OPEN.add(f)")[0];exec(src);stop[0]=1
FF=[p for p in src_files] if 'src_files' in globals() else None
L=sorted(p for p in pathlib.Path('/tmp/steward/tcllib-src/modules').rglob('*.tcl') if 1500<p.stat().st_size<12000 and p.name!='pkgIndex.tcl');PK.unlink(missing_ok=True);bad=0
key=lambda r:sorted((d['code'],d['range']['start']['line'],d['range']['start']['character'],d['message'][:80]) for d in ((r or {}).get('result') or {}).get('items',[]))
for i in range(int(A[3])):
    p=R.choice(L);a=W/f'x{i}'/p.name;b=W/f'y{i}'/p.name;T[a]=p.read_bytes().decode('utf-8','replace').replace('\r\n','\n');V[a]=1;opn(s,a,T[a]);h0=T[a]
    for _ in range(R.randint(1,10)):
        edit(a)
        if R.random()<.5:s.req('textDocument/diagnostic',{'textDocument':{'uri':U(a)}})
    ka=key(s.req('textDocument/diagnostic',{'textDocument':{'uri':U(a)}}));s.note('textDocument/didClose',{'textDocument':{'uri':U(a)}})
    opn(s,b,T[a]);kb=key(s.req('textDocument/diagnostic',{'textDocument':{'uri':U(b)}}));s.note('textDocument/didClose',{'textDocument':{'uri':U(b)}})
    if i%10==9:print(i+1,f'{time.time()-t0:.0f} s',flush=True)
    E1=lambda k:[x for x in k if x[0][0]=='E']
    if E1(ka)!=E1(kb):
        bad+=1;json.dump({'history':H[a],'text':T[a]},open(f'/tmp/log/incr-{os.path.basename(SRV)}-{SEED}-{i}.json','w'))
        if bad<4:print(i,p.name,'edited only',[x for x in E1(ka) if x not in E1(kb)][:2],'fresh only',[x for x in E1(kb) if x not in E1(ka)][:2],flush=True)
print(os.path.basename(SRV),A[3],'files, different',bad);s.p.kill();shutil.rmtree(W)
