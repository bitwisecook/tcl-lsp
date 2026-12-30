# analyser reports for Tcl's and Tk's own test files, one build against another
import subprocess,re,sys,os,glob,collections
from concurrent.futures import ThreadPoolExecutor
B=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/bin/')
R=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/tcl/')
F=[]
for d in sorted(glob.glob(R+'src-*')+glob.glob(R+'tk*')):
    m=re.search(r'(\d)[-.](\d)',os.path.basename(d));v='tcl%s.%s'%m.groups() if m else 'tcl8.6'
    F+=[(v,f) for f in sorted(glob.glob(d+'/tests/**/*.test',recursive=True)+glob.glob(d+'/library/**/*.tcl',recursive=True))]
def one(a):
    b,v,f=a
    try:o=subprocess.run([B+'tcl-'+b,'diag','--dialect',v,f],capture_output=True,text=True,errors='replace',timeout=120).stdout
    except subprocess.TimeoutExpired:return f,['TIMEOUT']
    return f,[re.sub(r'\s+',' ',l.split(f+':',1)[-1])[:170] for l in o.splitlines() if re.search(r': \w+ +[A-Z]\d+ ',l)]
new,old=sys.argv[1:3];X={}
with ThreadPoolExecutor(6) as e:
    for b in (new,old):X[b]=dict(e.map(one,[(b,v,f) for v,f in F]))
tot=collections.Counter();print(len(F),'files',{b:sum(map(len,X[b].values())) for b in X})
for v,f in F:
    a,b=collections.Counter(X[new][f]),collections.Counter(X[old][f]);A,G=a-b,b-a
    if A or G:
        code=lambda c:dict(collections.Counter(re.search(r' ([A-Z]\d+) ',l+' ').group(1) if ' ' in l else l for l in c.elements()))
        print(os.path.relpath(f,R),'ADDED',code(A),'GONE',code(G))
        if '-v' in sys.argv:[print('   +',l) for l in list(A)[:6]];[print('   -',l) for l in list(G)[:6]]
print('TTDONE')
