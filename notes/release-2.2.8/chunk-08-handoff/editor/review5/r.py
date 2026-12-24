import subprocess,sys,pathlib,concurrent.futures as cf
R=pathlib.Path(__file__).parent; ns={}; exec(open(sys.argv[1]).read(),ns); C=ns['C']
profs=(sys.argv[2] if len(sys.argv)>2 else 'full').split(','); vers=(sys.argv[3] if len(sys.argv)>3 else '8.6').split(','); V='-v' in sys.argv
M='/tmp/claude-0/s/409314351984/scratchpad/m/'; B={'old':M+'tcl-base','new':M+'tcl-new5'}; d=R/'o'; d.mkdir(exist_ok=True)
def sh(v,f):
    try: r=subprocess.run(['/root/.local/bin/tclsh'+v,str(f)],capture_output=True,text=True,timeout=10); return r.returncode,r.stdout,(r.stderr.splitlines() or [''])[0]
    except subprocess.TimeoutExpired: return 'TIMEOUT'
def one(a):
    n,s,p,v=a; f=d/f'{n}-{v}.tcl'; f.write_text(s); w=sh(v,f); r={}
    for b,x in B.items():
        q=subprocess.run([x,'opt','--profile',p,'--dialect','tcl'+v,str(f)],capture_output=True,text=True)
        o=d/f'{n}-{v}-{p}-{b}.tcl'; o.write_text(q.stdout); r[b]=(sh(v,o),q.stdout,q.returncode,q.stderr[-300:])
    return n,p,v,w,r
import os
if os.environ.get('ONLY'): C={k:v for k,v in C.items() if k in os.environ['ONLY'].split()}
with cf.ThreadPoolExecutor(2) as ex:
    for n,p,v,w,r in ex.map(one,[(n,s,p,v) for n,s in C.items() for p in profs for v in vers]):
        o,k=r['old'][0]==w,r['new'][0]==w
        st={(1,1):'ok',(0,1):'FIXED',(1,0):'REGRESSION',(0,0):'STILLBAD'}[(int(o),int(k))]
        df='' if r['old'][1]==r['new'][1] else 'outdiff'
        if 'panic' in r['new'][3]: print('PANIC',n)
        if st!='ok' or V or df: print(st,n,p,v,df,'want',w, '' if st=='ok' else ('old',r['old'][0],'new',r['new'][0]))
