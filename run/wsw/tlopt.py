# python3 tlopt.py NEW OLD DIR...: the optimiser's output of every file with both builds
import subprocess,os,sys,glob
from concurrent.futures import ThreadPoolExecutor
R=os.path.expanduser('~/src/tcl-lsp-steward/bin/tcl-');N,O=sys.argv[1:3]
F=[f for r in sys.argv[3:] for f in glob.glob(r+'/**/*.t*',recursive=True) if f.endswith(('.tcl','.test','.tm'))]
def one(f):
    g=[]
    for b in (N,O):
        try:g.append(subprocess.run([R+b,'opt','--profile','full',f],capture_output=True,timeout=240).stdout)
        except Exception as e:g.append(b'T')
    return f,g[0]==g[1],b'T' in g
L=list(ThreadPoolExecutor(5).map(one,F));print(len(L),'files; differ',[f for f,s,t in L if not s],'timeouts',sum(t for f,s,t in L))
