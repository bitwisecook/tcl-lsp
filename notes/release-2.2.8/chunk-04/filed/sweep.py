import re,sys,glob,subprocess,os,tempfile,json,concurrent.futures as cf
R='/home/user/tcl-lsp/tmp/';SH={'8.4':'tcl8.4.20','8.5':'tcl8.5.19','8.6':'tcl8.6.18','9.0':'tcl9.0.5','9.1':'tcl9.1.0'}
D='/home/user/wt-close/target/o1/debug/'
M={'opt':['opt'],'agg':['opt','--profile','aggressive'],'min':['minify'],'mincomp':['minify','--compact'],'minagg':['minify','--aggressive','--isolated']}
mode,rels,out=sys.argv[1],sys.argv[2].split(','),sys.argv[3]
def run(c,t=8,**k):
    try:r=subprocess.run(c,capture_output=True,timeout=t,stdin=subprocess.DEVNULL,**k);return [r.returncode,r.stdout.decode('utf8','replace'),r.stderr.decode('utf8','replace')]
    except subprocess.TimeoutExpired:return ['timeout','','']
k=lambda t:(t[0],t[1],t[2].split('\n')[0])
def job(j):
    f,n,s,r=j
    with tempfile.TemporaryDirectory() as d:
        p=d+'/s.tcl';open(p,'w').write(s)
        sh=lambda:run([R+SH[r]+'/unix/tclsh','s.tcl'],cwd=d,env={**os.environ,'TCL_LIBRARY':R+SH[r]+'/library'})
        A=sh()
        if mode=='vm':
            e={a:b for a,b in os.environ.items() if a!='TCL_LIBRARY'};X=run([D+'tclvm','--tcl-version',r,'s.tcl'],cwd=d,env=e);t=''
            X[2]=X[2]
        else:
            x=run([D+'tcl',*M[mode],'--no-colour','--dialect','tcl'+r,'s.tcl'],cwd=d);t=x[1]
            if x[0]!=0:return (f,n,r,'TOOLFAIL',x[2][:300],A,None,s)
            if t==s:return None
            open(p,'w').write(t);X=sh()
        return None if k(A)==k(X) else (f,n,r,'DIFF',t,A,X,s)
seen=set();J=[]
for f in sorted(glob.glob('/home/user/wt-audit/notes/release-2.2.8/chunk-04/**/*.tcl',recursive=True)):
    b=re.split(r'(?m)^### ',open(f).read()); b=b[1:] if len(b)>1 else ['whole\n'+b[0]]
    for x in b:
        n,s=x.split('\n',1)
        if s in seen: continue
        seen.add(s);J+=[(f.split('chunk-04/')[1],n,s,r) for r in rels]
with cf.ThreadPoolExecutor(4) as ex: res=[o for o in ex.map(job,J) if o]
json.dump(res,open(out,'w'))
g={}
for f,n,r,*_ in res:g.setdefault((f,n),[]).append(r)
print(mode,len(J),'runs',len(res),'bad',len(g),'programs')
