# slow.py BUILD...: time of one method rename beside many classes and many deleted or moved commands
import sys,time,tempfile;sys.path[:0]=['/tmp/steward-sets/run/wlsp'];import lsp
def prog(n,k):
    c=''.join(f'oo::class create C{i} {{method go {{}} {{return {i}}}}}\n' for i in range(n))
    m={'moves':''.join(f'proc h{i} {{}} {{}}\nrename h{i} g{i}\n' for i in range(n)),'dels':''.join(f'set o{i} [C{i} new]\n$o{i} go\n$o{i} destroy\n' for i in range(n)),'both':''.join(f'rename C{i} D{i}\nD{i} create x{i}\nx{i} go\nx{i} destroy\n' for i in range(n))}[k]
    return 'oo::class create Z {method target {} {return z}}\nset z [Z new]\n$z target\n'+c+m
for b in sys.argv[1:]:
    for k in ('moves','dels','both'):
        for n in (50,200,400):
            t=prog(n,k);r=tempfile.mkdtemp(prefix='steward-sl');open(r+'/m.tcl','w').write(t);s=lsp.S(b,r);s.open('m.tcl',t);s.settle('m.tcl');a=time.time()
            try:e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u('m.tcl')},'position':lsp.pos(t,t.index('target')),'newName':'zap'});w='refused' if not e or 'error' in e else 'edits'
            except Exception as x:w=repr(x)[:40]
            print(b,k,n,w,f'{time.time()-a:.2f}s',flush=True);s.close()
