"""usage: run.py TCL [profiles] [cases-substring]; each case: tclsh output of source vs of `tcl opt` output"""
import subprocess,sys,tempfile,pathlib,concurrent.futures as cf
exec(open(pathlib.Path(__file__).with_name('cases_tr.py')).read())
tcl=sys.argv[1]; profs=(sys.argv[2] if len(sys.argv)>2 else 'full').split(','); vers=(sys.argv[3] if len(sys.argv)>3 else '8.6').split(',')
d=pathlib.Path(tempfile.mkdtemp())
def sh(v,f):
  try:
      r=subprocess.run([f'/root/.local/bin/tclsh{v}',str(f)],capture_output=True,text=True,timeout=5); return r.returncode,r.stdout,(r.stderr.splitlines() or [''])[0]
  except subprocess.TimeoutExpired: return 'HANG','',''
def one(a):
    n,s,p,v=a; f=d/f'{n}-{v}.tcl'; f.write_text(s); o=d/f'{n}-{v}-{p}.tcl'
    r=subprocess.run([tcl,'opt','--profile',p,'--dialect','tcl'+v,str(f)],capture_output=True,text=True); o.write_text(r.stdout)
    w,g=sh(v,f),sh(v,o); return n,p,v,w,g,r.stdout!=s,r.stdout
import os
ONLY=os.environ.get('ONLY','').split()
if ONLY: C={k:v for k,v in C.items() if any(k.startswith(o) for o in ONLY)}
jobs=[(n,s,p,v) for n,s in C.items() for p in profs for v in vers]; bad=0
with cf.ThreadPoolExecutor(2) as ex:
    for n,p,v,w,g,ch,out in ex.map(one,jobs):
        if w!=g: bad+=1; print('BAD',n,p,v,'want',w,'got',g)
        elif '-v' in sys.argv: print('ok ',n,p,v,w[1].strip() or w[2],'O122' if 'O122' in out else 'changed' if ch else '')
print(len(jobs),'runs',bad,'bad')
