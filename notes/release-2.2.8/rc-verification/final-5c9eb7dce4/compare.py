import json,os,sys
O='/tmp/steward-rc/old-171/out/';N='/tmp/steward-rc/out/'
fs=[os.path.relpath(os.path.join(d,f),N) for d,_,x in os.walk(N) for f in x if f.endswith('.json')]
def walk(a,b,p,out):
    if type(a)!=type(b):out.append((p,a,b))
    elif isinstance(a,dict):
        for k in sorted(set(a)|set(b)):walk(a.get(k),b.get(k),p+'/'+str(k),out)
    elif isinstance(a,list):
        if len(a)!=len(b):out.append((p+'#len',len(a),len(b)))
        for i,(x,y) in enumerate(zip(a,b)):walk(x,y,p+'/%d'%i,out)
    elif a!=b:out.append((p,a,b))
import re
skip=re.compile(r'(mtime|sha256|hash|version|revision|elapsed|duration|time|seconds|path|binary|build|products|uri|cmd|command|pid|size)',re.I)
for f in sorted(fs):
    if not os.path.exists(O+f):print('only now',f);continue
    a,b=json.load(open(O+f)),json.load(open(N+f));o=[];walk(a,b,'',o)
    k=[x for x in o if not skip.search(x[0]) and not ('/tmp' in str(x[1]) and '/tmp' in str(x[2]))]
    st=[x for x in k if re.search('status|outcome|pass|match|result',x[0])]
    print(f,'differences',len(o),'of content',len(k),'of status',len(st))
    for x in k[:4]:print('    ',x[0][:110],'|',str(x[1])[:150],'|',str(x[2])[:150])
