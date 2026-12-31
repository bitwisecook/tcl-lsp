"""Tcllib's own tests under tclsh with its code formatted by a build: python3 fmtlib.py TREE OUT.json [8.6]
make a tree: python3 fmtlib.py --format BIN ORIG NEW   (formats every module .tcl and .test file in place in a copy)
compare: python3 fmtlib.py --diff A.json B.json"""
import sys,os,re,json,glob,subprocess,shutil
from concurrent.futures import ThreadPoolExecutor
J=int(os.environ.get('J','3'))
if sys.argv[1]=='--format':
    b,o,n=sys.argv[2:5];shutil.rmtree(n,ignore_errors=True);shutil.copytree(o,n);F=sorted(glob.glob(n+'/modules/*/*.tcl')+(glob.glob(n+'/modules/*/*.test') if os.environ.get('TESTS') else []));c=x=0
    def f(p):
        r=subprocess.run(['prlimit','--cpu=60',b,'format','--dialect','tcl8.6',p],capture_output=True)
        old=open(p,'rb').read()
        if r.returncode or not r.stdout.strip():return 'fail' if old.strip() else 'same'
        out=r.stdout.replace(('\n# file: '+p).encode(),b'');open(p,'wb').write(out);return 'changed' if out!=old else 'same'
    with ThreadPoolExecutor(J) as e:R=list(e.map(f,F))
    print({k:R.count(k) for k in set(R)},[p for p,r in zip(F,R) if r=='fail'][:10])
elif sys.argv[1]=='--diff':
    a,b=(json.load(open(p)) for p in sys.argv[2:4]);d=[k for k in a if a[k]!=b.get(k)]
    print(len(a),'test files; other result',len(d));[print(' ',k,a[k],'=>',b.get(k)) for k in d]
else:
    t,o=sys.argv[1:3];v=(sys.argv[3:] or ['8.6'])[0];open(t+'/drv.tcl','w').write('lassign $argv m f; lappend auto_path $m; set argv {}; set argc 0; set argv0 $f; package require tcltest; namespace import ::tcltest::*; if {[catch {source $f} e]} {puts stderr "ABORT $e"}; catch {::tcltest::cleanupTests}\n');K=sorted(os.path.relpath(p,t+'/modules') for p in glob.glob(t+'/modules/*/*.test'));want=os.environ.get('ONLY');K=[k for k in K if not want or re.search(want,k)]
    def g(k):
        try:r=subprocess.run(['prlimit','--cpu=20','tclsh'+v,os.path.abspath(t+'/drv.tcl'),os.path.abspath(t+'/modules'),os.path.basename(k)],cwd=os.path.dirname(f'{t}/modules/{k}'),stdin=subprocess.DEVNULL,capture_output=True,text=True,errors='replace',timeout=90)
        except subprocess.TimeoutExpired:return k,['timeout']
        s=r.stdout+r.stderr;ab=re.findall(r'(?m)^ABORT .*',s);M=list(re.finditer(r'Total\s+(\d+)\s+Passed\s+(\d+)\s+Skipped\s+(\d+)\s+Failed\s+(\d+)',s));m=M[0] if M else None
        return k,([*map(int,m.groups())]+sorted(set(re.findall(r'(?m)^==== (\S+) .*FAILED$',s)))+[x[:80].replace(t,'') for x in ab]) if m else ['none',r.returncode,s.strip().split('\n')[-1][:100].replace(t,'')]
    with ThreadPoolExecutor(J) as e:R=dict(e.map(g,K))
    json.dump(R,open(o,'w'),indent=0);print(len(R),'files; with a total',sum(isinstance(x[0],int) for x in R.values()),'tests',sum(x[0] for x in R.values() if isinstance(x[0],int)),'timeouts',sum(x==['timeout'] for x in R.values()))
