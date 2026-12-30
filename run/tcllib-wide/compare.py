# compare.py NEW OLD...: FILES=list BIN=folder with tcl-NAME, CACHE=folder for one report file a build; prints every differing line, W123 on
import subprocess,sys,re,collections,json,os
from concurrent.futures import ThreadPoolExecutor
F=open(os.environ['FILES']).read().split();B=sys.argv[1:];C=os.environ.get('CACHE','cache');os.makedirs(C,exist_ok=True)
def f(a):
    b,p=a;r=subprocess.run([os.environ.get('BIN','bin')+'/tcl-'+b,'diag','--enable','W123','--dialect','tcl8.6',p],capture_output=True,text=True,timeout=1500);assert 'diagnostics=' in r.stderr,(b,p,r.stderr[:200])
    return p,sorted({(m[2],m[4],m[5][:110]) for m in re.finditer(r'(?m)^(/\S+?):(\d+):(\d+): \w+ +([A-Z]+\d+) +(.*)$',r.stdout)})
d={}
for b in B:
    c=f'{C}/{b}{os.environ.get("SUF","")}.json'
    if not os.path.exists(c):
        F2=sorted(F,key=os.path.getsize,reverse=True)
        with ThreadPoolExecutor(int(os.environ.get('J','4'))) as e:json.dump(dict(e.map(f,[(b,p) for p in F2])),open(c,'w'))
    d[b]={p:{tuple(x) for x in v} for p,v in json.load(open(c)).items()}
for o in B[1:]:
    c=collections.Counter()
    for p in F:
        x,y=d[B[0]][p],d[o][p]
        for s,z in (('ADDED',x-y),('REMOVED',y-x)):
            for q in sorted(z):c[s,q[1]]+=1;print(B[0],'vs',o,s,re.split('tcllib-(?:src|wide)/',p)[-1],*q)
    print('==',B[0],'against',o,dict(c),'totals',sum(map(len,d[B[0]].values())),sum(map(len,d[o].values())),len(F),'files')
