import re,sys,subprocess,os,tempfile,concurrent.futures as cf
R='/home/user/tcl-lsp/tmp/';SH={'8.4':'tcl8.4.20','8.5':'tcl8.5.19','8.6':'tcl8.6.18','9.0':'tcl9.0.5','9.1':'tcl9.1.0'}
NEW='/tmp/claude-0/s/020801056972/scratchpad/review3308/new'; BASE='/home/user/tcl-lsp/tmp/tcl-base'
def sh(r,s):
    with tempfile.TemporaryDirectory() as d:
        open(d+'/s.tcl','w').write(s)
        try:p=subprocess.run([R+SH[r]+'/unix/tclsh','s.tcl'],cwd=d,capture_output=True,timeout=10,env={**os.environ,'TCL_LIBRARY':R+SH[r]+'/library'})
        except subprocess.TimeoutExpired:return('timeout',)
        return p.returncode,p.stdout.decode(errors='replace'),p.stderr.decode(errors='replace').split('\n')[0]
def opt(b,r,s):
    p=subprocess.run([b,'opt','--source',s,'--profile','full','--no-colour','--dialect','tcl'+r],capture_output=True,text=True)
    if p.returncode or 'panick' in p.stderr:return 'TOOLFAIL '+p.stderr
    return p.stdout
def one(j):
    n,s,r=j;A=sh(r,s);o=opt(NEW,r,s);B=sh(r,o)
    if A==B:return n,r,None,o,A,B,None
    o2=opt(BASE,r,s);return n,r,1,o,A,B,sh(r,o2)==A
if __name__=='__main__':
    rs=sys.argv[1].split(',');v='-v' in sys.argv
    J=[]
    for f in [x for x in sys.argv[2:] if x!='-v']:
        for b in re.split(r'(?m)^### ',open(f).read())[1:]:
            n,s=b.split('\n',1);J+=[(n,s,r) for r in rs]
    with cf.ThreadPoolExecutor(4) as ex:
        for n,r,bad,o,A,B,bok in ex.map(one,J):
            if bad:print(f'=== BAD {n} [{r}] base_ok={bok}\n{o.rstrip()}\n want {A}\n got  {B}',flush=True)
            elif v:print(f'--- {n} [{r}]\n{o.rstrip()}')
    print(len(J),'done')
