import re,subprocess,sys,os,glob,tempfile,ast
from concurrent.futures import ThreadPoolExecutor
S=os.path.dirname(os.path.abspath(__file__)); tcl=sys.argv[1]; out=sys.argv[2]
progs=[]
for f in ('sugar.txt','optj.txt','jimw.txt'): progs+=open(S+'/'+f).read().split('%%\n')
if os.path.exists(S+'/iss.md'): progs+=re.findall(r'```tcl\n(.*?)```',open(S+'/iss.md').read(),re.S)
for f in sorted(glob.glob('/home/user/wt-base/rust/tcl-cli/tests/*opt*.rs')+glob.glob('/home/user/wt-base/rust/tcl-lsp-core/tests/minify*.rs')):
    src=open(f).read()
    for m in re.finditer(r'r#"(.*?)"#|"((?:[^"\\]|\\.)*)"',src,re.S):
        t=m.group(1)
        if t is None:
            t=re.sub(r'\\\n\s*','',m.group(2)).replace('\\\\','\0').replace('\\n','\n').replace('\\t','\t').replace('\\"','"').replace('\0','\\')
        if 'puts' in t and ('set ' in t or 'proc' in t): progs.append(t)
progs=list(dict.fromkeys(progs))
def run(t):
    with tempfile.NamedTemporaryFile('w',suffix='.tcl',dir=S+'/tmpb') as h:
        h.write(t); h.flush()
        try: r=subprocess.run([S+'/jimsh',h.name],capture_output=True,text=True,timeout=5,errors='replace',cwd=S+'/tmpb',stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired: return None
        return r.stdout,r.returncode
def one(t):
    w=run(t)
    if w is None: return None
    with tempfile.NamedTemporaryFile('w',suffix='.tcl',dir=S+'/tmpb') as h:
        h.write(t); h.flush()
        o=subprocess.run([tcl,'opt','--profile','full','--dialect','jim',h.name],capture_output=True,text=True,errors='replace')
    if o.returncode: return ('TOOL',t,o.stderr[:200])
    g=run(o.stdout)
    n=o.stdout.count('\n# O')
    return ('OK' if g==w else 'BAD',t,o.stdout,w,g,n)
os.makedirs(S+'/tmpb',exist_ok=True)
with ThreadPoolExecutor(2) as ex: res=[r for r in ex.map(one,progs) if r]
bad=[r for r in res if r[0]!='OK']
print(len(progs),'programs',len(res),'valid',len(bad),'wrong',sum(r[5] for r in res if len(r)>5),'rewrites')
with open(out,'w') as h:
    for r in bad: h.write('=====\n'+r[1]+'\n--- '+'\n'.join(map(str,r[2:]))+'\n')
