import subprocess,glob,re,collections,sys
from concurrent.futures import ThreadPoolExecutor
S='/tmp/claude-0/s/431848719114/scratchpad/bin/'
F=sorted(glob.glob('/home/user/tcl-lsp/tmp/tcllib-2.0/modules/**/*.tcl',recursive=True))
def o(b,f):
    try: t=subprocess.run([S+b,'opt',*sys.argv[4:],'--dialect','tcl8.6',f],capture_output=True,text=True,timeout=120).stdout
    except subprocess.TimeoutExpired: return None
    return collections.Counter(re.findall(r'^# (O\d+)',t,re.M))
def j(f): return f,o(sys.argv[1],f),o(sys.argv[2],f)
A,B=collections.Counter(),collections.Counter(); to=0
with ThreadPoolExecutor(int(sys.argv[3])) as x:
    for f,a,b in x.map(j,F):
        if a is None or b is None: to+=1; continue
        A+=a; B+=b
        if a!=b: print(f.split('modules/')[1],dict(a-b),dict(b-a),flush=True)
print(len(F),'files',to,'timeouts',sum(A.values()),'->',sum(B.values()),'lost',dict(A-B),'gained',dict(B-A))
