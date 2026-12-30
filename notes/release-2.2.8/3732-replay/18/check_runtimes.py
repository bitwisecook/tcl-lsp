"""check_runtimes.py TCLVM RUN_SCRIPT file...: line differences from tclsh per runtime and release"""
import sys,subprocess as S,difflib,os
from concurrent.futures import ThreadPoolExecutor as T
vm,sa=sys.argv[1:3]; vs=os.environ.get('V','8.4 8.5 8.6 9.0 9.1').split()
def r(c,f):
    try: x=S.run(c,capture_output=True,timeout=40,cwd='/tmp',stdin=S.DEVNULL); o=x.stdout.decode('latin1').splitlines(); e=[l.removeprefix('error: ') if c[0]==sa else l for l in x.stderr.decode('latin1').splitlines() if l.strip()][:1]; return o+['ERR '+q for q in e]
    except S.TimeoutExpired: return ['TIMEOUT']
def one(f):
    f=os.path.abspath(f); out={}
    for v in vs:
        w=r([f'tclsh{v}',f],f)
        for n,c in(('vm',[vm,'--tcl-version',v,f]),('sa',[sa,'--quiet','--tcl-version',v,f])):
            g=r(c,f)
            d=[l for l in difflib.unified_diff(w,g,lineterm='',n=0) if l[:2] not in('--','++','@@')]
            out.setdefault((n,'\n     '.join(x[:260] for x in d[:24])),[]).append(v)
    s=[f'== {os.path.basename(f)}']
    for (n,d),v in out.items(): s.append(f'  {n} {",".join(v)}: '+('same' if not d else '\n     '+d))
    return '\n'.join(s)
with T(4) as e:
    for o in e.map(one,sys.argv[3:]): print(o)
