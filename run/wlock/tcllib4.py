"""tcllib4.py run BUILD OUT.json : diag, opt, minify, format (twice) of every Tcllib file: exit code, CPU seconds, text.  cmp NEW.json OLD.json DIR : crashes, slow files, differences (written to DIR)."""
import sys,json,subprocess,os,time,tempfile,pathlib,difflib,collections,threading
from concurrent.futures import ThreadPoolExecutor
FILES=[f for l in('files-src','files-wide') for f in open('/tmp/steward/run/'+l).read().split()]
short=lambda p:p.split('/tcllib-')[-1].split('/',1)[1]
def go(cmd,limit=900):
    with tempfile.TemporaryFile() as o,tempfile.TemporaryFile() as e:
        a=time.time();p=subprocess.Popen(['prlimit',f'--cpu={limit}']+cmd,stdout=o,stderr=e,stdin=subprocess.DEVNULL);_,st,ru=os.wait4(p.pid,0);p.returncode=0
        o.seek(0);e.seek(0);return dict(rc=os.waitstatus_to_exitcode(st),cpu=round(ru.ru_utime+ru.ru_stime,2),mem=ru.ru_maxrss//1024,out=o.read().decode('utf-8','replace'),err=e.read().decode('utf-8','replace')[-600:])
def one(a):
    b,p=a;B='/home/user/bin/tcl-'+b;r={}
    C=os.environ.get('ONLY','diag,opt,minify,format').split(',')
    for c in C:r[c]=go([B,c,'--dialect','tcl8.6',p])
    if 'format' in C and r['format']['rc']==0:
        with tempfile.TemporaryDirectory() as d:
            q=os.path.join(d,os.path.basename(p));open(q,'w',newline='').write(r['format']['out']);z=go([B,'format','--dialect','tcl8.6',q]);r['again']=z;z['same']=z['out']==r['format']['out'];z['out']='' if z['same'] else z['out']
    return p,r
if sys.argv[1]=='run':
    F=sorted(FILES,key=os.path.getsize,reverse=True)[int(os.environ.get('SKIP','0')):][:int(os.environ.get('N','99999'))]
    with ThreadPoolExecutor(4) as e:R=dict(e.map(one,[(sys.argv[2],p) for p in F]))
    json.dump(R,open(sys.argv[3],'w'));print(sys.argv[2],len(R),'files',{c:round(sum(r[c]['cpu'] for r in R.values())) for c in('diag','opt','minify','format') if all(c in r for r in R.values())},'CPU s; not the same twice:',sum(not r.get('again',{}).get('same') for r in R.values()))
else:
    A,B=json.load(open(sys.argv[2])),json.load(open(sys.argv[3]));D=pathlib.Path(sys.argv[4]);D.mkdir(exist_ok=True)
    for n,X in(('new',A),('old',B)):
        for c in('diag','opt','minify','format','again'):
            k=collections.Counter(r[c]['rc'] for r in X.values() if c in r);print(n,c,'exit codes',dict(k))
            for p,r in X.items():
                if c in r and (r[c]['rc'] not in(0,1) or 'panicked' in r[c]['err']):print('  CRASH',n,c,r[c]['rc'],short(p),r[c]['err'][-200:])
    for c in('diag','opt','minify','format'):
        ps=[p for p in A if p in B];d=[p for p in ps if A[p][c]['out']!=B[p][c]['out']]
        print(f'== {c}: {len(ps)} files, CPU {sum(A[p][c]["cpu"] for p in ps):.0f} s against {sum(B[p][c]["cpu"] for p in ps):.0f}, largest memory {max(A[p][c]["mem"] for p in ps)} MB against {max(B[p][c]["mem"] for p in ps)}, {len(d)} files differ, exit code differs {[(short(p),A[p][c]["rc"],B[p][c]["rc"]) for p in ps if A[p][c]["rc"]!=B[p][c]["rc"]][:10]}')
        s=sorted(((A[p][c]['cpu']/max(.05,B[p][c]['cpu']),A[p][c]['cpu'],B[p][c]['cpu'],short(p)) for p in ps if A[p][c]['cpu']-B[p][c]['cpu']>.3),reverse=True)
        print('   slower by 0.3 s and 30%:',[x for x in s if x[0]>1.3][:15])
        with open(D/f'{c}.diff','w') as f:
            for p in d:f.writelines(x if x.endswith('\n') else x+'\n' for x in difflib.unified_diff(B[p][c]['out'].splitlines(1),A[p][c]['out'].splitlines(1),'old/'+short(p),'new/'+short(p),n=2))
    u=[p for p,r in A.items() if not r.get('again',{}).get('same')];print('format not the same twice, new:',len(u),[short(p) for p in u][:20],'old:',sum(not r.get('again',{}).get('same') for r in B.values()))
    with open(D/'twice.diff','w') as f:
        for p in u:
            if 'again' in A[p]:f.writelines(difflib.unified_diff(A[p]['format']['out'].splitlines(1),A[p]['again']['out'].splitlines(1),'once/'+short(p),'twice/'+short(p),n=2))
