"""Compare tclvm with the pinned tclsh releases over a directory of small cases."""
import subprocess,sys,os,re,json,hashlib,concurrent.futures as cf
S='/tmp/claude-0/s/553439681076/scratchpad'
vm=os.environ.get('VM','/home/user/tcl-lsp/target/opt1/debug/tclvm')
d=sys.argv[1]; pat=sys.argv[2] if len(sys.argv)>2 else '.'
show=int(os.environ.get('SHOW','400'))
files=sorted(f for f in os.listdir(d) if f.endswith('.tcl') and re.search(pat,f))
drv=S+'/driver.tcl'
open(drv,'w').write('''foreach ::zf $argv {
 puts "@@@ $::zf"
 foreach ::zv {s a c e m o q n i k z r x y l g v} {catch {unset ::$::zv}}
 set ::zc [catch {source $::zf} ::zm]
 puts "RC $::zc $::zm"
 if {$::zc == 1} {puts "EI $::errorInfo"}
}
''')
def run(cmd):
    r=subprocess.run(cmd,cwd=d,capture_output=True,timeout=300)
    return (r.stdout+b'\nSTDERR'+r.stderr).decode('utf8','replace')
def split(t):
    p=re.split(r'^@@@ (.*)\n',t,flags=re.M); return dict(zip(p[1::2],p[2::2])),p[-1]
jobs={}
N=8
VS=os.environ.get('VERS','8.4 8.5 8.6 9.0 9.1').split()
cf_=S+'/cache-'+os.path.basename(d.rstrip('/'))+'.json'
cache=json.load(open(cf_)) if os.path.exists(cf_) else {}
key=lambda v,f:hashlib.sha1((v+f+open(d+'/'+f).read()).encode()).hexdigest()
def oracle(v,ch):
    miss=[f for f in ch if key(v,f) not in cache]
    if miss:
        r,_=split(run(['tclsh'+v,drv]+miss))
        for f in miss: cache[key(v,f)]=r.get(f)
    return {f:cache[key(v,f)] for f in ch}
with cf.ThreadPoolExecutor(4) as ex:
    for v in VS:
        for k in range(N):
            ch=files[k::N]
            if ch: jobs[v,k]=(ex.submit(oracle,v,ch),ex.submit(run,[vm,'--tcl-version',v,drv]+ch),ch)
bad={}
tot=0
for (v,k),(a,b,ch) in jobs.items():
    A=a.result();B,_=split(b.result())
    for f in ch:
        tot+=1
        if A.get(f)!=B.get(f): bad.setdefault(f,{})[v]=(A.get(f),B.get(f))
json.dump(cache,open(cf_,'w'))
print(tot,'runs',sum(map(len,bad.values())),'mismatches in',len(bad),'files')
for f,vs in sorted(bad.items()):
    v=next(iter(vs)); a,b=vs[v]
    print('==',f,' '.join(vs)); 
    if show: print('  tcl:',(a or 'NONE')[:show].replace('\n','\n       '),'\n  vm: ',(b or 'NONE')[:show].replace('\n','\n       '))
