"""fold.py SERVER SEED N: random edits with wide characters, then foldingRange / symbols / tokens: an 'error ... panicked' answer is a fault; the text is cut down to few lines"""
import sys,os
A=sys.argv[:];os.environ.update(FILES='1',END='compare');sys.argv=[A[0],A[1],A[2],'0']
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'storm.py')).read().split("for f in F[:N]:OPEN.add(f)")[0];exec(src);stop[0]=1
L=sorted(p for p in pathlib.Path('/tmp/steward/tcllib-src/modules').rglob('*.tcl') if 800<p.stat().st_size<9000 and p.name!='pkgIndex.tcl');PK.unlink(missing_ok=True);seen=collections.Counter();k=0
def err(t,m='foldingRange'):
    global k
    k+=1;u=f'file:///t/z{k}.tcl';s.note('textDocument/didOpen',{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':t}});r=s.req('textDocument/'+m,{'textDocument':{'uri':u}},60);s.note('textDocument/didClose',{'textDocument':{'uri':u}})
    return r['error']['message'] if isinstance(r,dict) and 'panick' in str(r.get('error','')) else None
for i in range(int(A[3])):
    p=R.choice(L);f=W/'t.tcl';T[f]=p.read_text(errors='replace');V[f]=1;H[f]=[T[f]];s0=s.note;s.note=lambda *a:None
    for _ in range(8):edit(f)
    s.note=s0
    for m in('foldingRange','documentSymbol','semanticTokens/full'):
        e=err(T[f],m)
        if e:
            seen[m]+=1
            if seen[m]<3:
                x=T[f].split('\n');n=len(x)//2
                while n:
                    j=0
                    while j<len(x):
                        y=x[:j]+x[j+n:]
                        if err('\n'.join(y),m):x=y
                        else:j+=n
                    n//=2
                print(m,p.name,e[:160],'\n   ',repr('\n'.join(x))[:400],flush=True)
print(A[3],'files',dict(seen));s.p.kill();shutil.rmtree(W)
