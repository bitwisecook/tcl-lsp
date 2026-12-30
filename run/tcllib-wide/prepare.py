# prepare.py TCLLIB-SOURCE TARGET: Tcl scripts in Tcllib that don't end in .tcl (known by their first lines), .test and .testsuite files; copies them under a .tcl name and writes TARGET/files-wide
import os,re,shutil,sys
S,D=map(os.path.abspath,sys.argv[1:3]);L=[];C={}
for d,_,fs in os.walk(S):
    if '/.git' in d:continue
    for f in fs:
        p=os.path.join(d,f)
        if f.endswith('.tcl') or os.path.islink(p):continue
        h=open(p,'rb').read(600);e='test' if f.endswith(('.test','.testsuite')) else None
        if not e and b'\0' not in h:
            t='\n'.join(h.decode('utf8','replace').split('\n')[:8])
            if re.search(r'^#!.*(tclsh|wish|tclkit)|exec\s+\S*(tclsh|wish)|^#.*-\*-\s*tcl\s*-\*-',t,re.M) and not f.endswith(('.man','.html','.md','.n','.txt')):e='script'
        if e:
            q=os.path.join(D,os.path.relpath(p,S)+'.tcl');os.makedirs(os.path.dirname(q),exist_ok=True);shutil.copy(p,q);L.append(q);C[e]=C.get(e,0)+1
open(D+'/files-wide','w').write('\n'.join(sorted(L))+'\n');print(C,sum(map(os.path.getsize,L)))
