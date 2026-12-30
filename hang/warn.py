# python3 warn.py NEW OLD [skip]: warnings kept by times.py, per code, and the lines that differ; files that OLD or NEW didn't finish are named
import sys,os,re,collections
N,O=sys.argv[1:3];d='/tmp/r/times/';a=collections.Counter();un=[]
def rd(b,f):
    t=open(f'{d}{b}/{f}',errors='replace').read();return {(m[1],m[2],m[3][:100]) for m in re.finditer(r'(?m)^/\S+?:(\d+:\d+): \w+ +([A-Z]+\d+) +(.*)$',t)}
for f in sorted(os.listdir(d+N)):
    if not os.path.exists(f'{d}{O}/{f}'):un.append(f);continue
    x,y=rd(N,f),rd(O,f)
    if (not x and y) or (x and not y):un.append(f'{f[-22:]} {len(x)}/{len(y)}');continue
    for s,z in(('NEW',x-y),('GONE',y-x)):
        for q in sorted(z,key=lambda q:tuple(map(int,q[0].split(':')))):a[s,q[1]]+=1;print(s,f.split('tests_')[-1],*q)
print(dict(a),'one side empty:',un)
