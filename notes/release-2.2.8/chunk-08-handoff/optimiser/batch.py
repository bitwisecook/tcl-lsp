"""batch.py TCL SET [ONLY-prefixes] : like the per-case runners, but one `tcl opt` per (profile, version).
With --check N, compares every Nth batched output with a single-file run."""
import subprocess,sys,tempfile,pathlib,re,concurrent.futures as cf
O=pathlib.Path(__file__).resolve().parent
SETS={'sw':'cases_switch.py','3495':'cases_3495.py','3496':'cases_3496.py','3456':'cases_3456.py','3441c':'cases_3441c.py','3441b':'cases_3441b.py','3441':'cases_3441.py','run':'cases.py','F':'cases_dn.py','nx':'cases_nx.py','id':'cases_id.py','cc':'cases_cc.py','tr':'cases_tr.py','nb':'cases_nb.py','ch':'cases_ch.py','tw':'cases_tw.py'}
P='full,standard,aggressive,readability'.split(',');V='8.4,8.5,8.6,9.0,9.1'.split(',')
tcl=sys.argv[1];sets=[a for a in sys.argv[2:] if a in SETS];chk=int(sys.argv[sys.argv.index('--check')+1]) if '--check' in sys.argv else 0
d=pathlib.Path(tempfile.mkdtemp())
C={}
for s in sets:
    src=(O/SETS[s]).read_text();ns={'__file__':str(O/SETS[s])};exec(src,ns)
    for k,v in ns['C'].items():
        if s!='F' or k.startswith('F'): C[f'{s}_{k}']=v
import os
def sh(v,f):
    e={k:x for k,x in os.environ.items() if k!='TCL_LIBRARY'}
    r=subprocess.run([f'/root/.local/bin/tclsh{v}',str(f)],capture_output=True,text=True,timeout=20,env=e); return r.returncode,r.stdout,(r.stderr.splitlines() or [''])[0]
names=list(C)
for i,n in enumerate(names):
    (d/f'{i}.tcl').write_text(C[n])
def opt(p,v,fs): 
    r=subprocess.run([tcl,'opt','--no-colour','--profile',p,'--dialect','tcl'+v,*map(str,fs)],capture_output=True,text=True);return r.stdout
def batch(a):
    p,v=a;sep=d/'zz';w=d/f'b-{p}-{v}';w.mkdir();fs=[]
    for i,n in enumerate(names):
        m=w/f'{i}a.tcl';m.write_text(f'puts @@{i}@@\n');f=w/f'{i}b.tcl';f.write_text(C[n]);fs+=[m,f]
    m=w/'end.tcl';m.write_text('puts @@END@@\n');fs.append(m)
    out=opt(p,v,fs);parts=re.split(r'(?m)^puts @@(\w+)@@\n',out);return p,v,dict(zip(parts[1::2],parts[2::2]))
with cf.ThreadPoolExecutor(4) as ex:
    want={k:r for k,r in zip([(i,v) for i in range(len(names)) for v in V],ex.map(lambda a:sh(a[1],d/f'{a[0]}.tcl'),[(i,v) for i in range(len(names)) for v in V]))}
    B=list(ex.map(batch,[(p,v) for p in P for v in V]))
    jobs=[];bad=0;chg=0
    for p,v,parts in B:
        assert len(parts)==len(names)+1,(p,v,len(parts))
        for i,n in enumerate(names):
            t=parts[str(i)];f=d/f'o-{p}-{v}-{i}.tcl';f.write_text(t);jobs.append((i,p,v,f,t));chg+=t.strip()!=C[n].strip()
    for (i,p,v,f,t),g in zip(jobs,ex.map(lambda j:sh(j[2],j[3]),jobs)):
        w=want[i,v]
        if w!=g: bad+=1;print('BAD',names[i],p,v,'want',w,'got',g)
    if chk:
        J=jobs[::chk];diff=0
        norm=lambda s:s.split('\n# -------------\n# optimised')[0].strip()
        for (i,p,v,f,t),o in zip(J,ex.map(lambda j:opt(j[1],j[2],[d/f'{j[0]}.tcl']),J)):
            if norm(o)!=t.strip(): diff+=1;print('DIFF',names[i],p,v,repr(norm(o))[:300],repr(t.strip())[:300])
        print('single-vs-batch',len(J),'checked',diff,'differ')
print(' '.join(sets),len(jobs),'runs',bad,'bad',chg,'rewritten')
