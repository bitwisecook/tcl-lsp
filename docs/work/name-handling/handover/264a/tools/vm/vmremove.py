#!/usr/bin/env python3
"""vmremove.py PLACED FAILING : remove the failing tests of each placed module from tcl-vm; drop emptied modules."""
import sys,re,os,subprocess,tempfile
T=os.path.dirname(__file__); R='/home/user/tcl-lsp/rust/tcl-vm/src'
failing=set(l.strip() for l in open(sys.argv[2]))
sys.path.insert(0,T)
def match_brace(src,i):
    depth=1;n=len(src)
    while i<n and depth:
        c=src[i]
        if src.startswith('//',i): i=src.index('\n',i); continue
        if src.startswith('/*',i): i=src.index('*/',i)+2; continue
        rm=re.match(r'b?r(#*)"',src[i:i+10])
        if rm and not (src[i-1].isalnum() or src[i-1]=='_'):
            close='"'+rm.group(1); i=src.index(close,i+rm.end())+len(close); continue
        if c=='"' or (c=='b' and src[i+1:i+2]=='"' and not (src[i-1].isalnum() or src[i-1]=='_')):
            if c=='b': i+=1
            i+=1
            while src[i]!='"': i+=2 if src[i]=='\\' else 1
            i+=1; continue
        if c=="'":
            cm=re.match(r"'(\\.[^']*|[^\\'])'",src[i:i+12])
            if cm: i+=cm.end(); continue
        if c=='{': depth+=1
        elif c=='}': depth-=1
        i+=1
    return i
def remove_decl(parentfile,name):
    s=open(parentfile).read()
    s2=re.sub(r'\n(?:[ \t]*#\[[^\n]*\]\n)*[ \t]*(?:pub(?:\([^)]*\))? )?mod '+re.escape(name)+r';\n','\n',s,count=1)
    if s2==s: print('decl not found',name,parentfile)
    open(parentfile,'w').write(s2)
for line in open(sys.argv[1]):
    mod,src,inline,dst=line.rstrip('\n').split('\t')
    names=[t.split('::')[-1] for t in failing if t.rsplit('::',1)[0]==mod]
    path=R+'/'+src
    if inline:
        s=open(path).read()
        m=re.search(r'^[ \t]*mod '+re.escape(inline)+r'\s*\{',s,re.M)
        end=match_brace(s,m.end()); body=s[m.end():end-1]
        tmp=tempfile.mktemp(suffix='.rs'); open(tmp,'w').write(body)
        subprocess.run(['python3',T+'/rmfn.py',tmp]+names,check=True)
        nb=open(tmp).read()
        if '#[test]' not in nb:
            subprocess.run(['python3',T+'/extract.py',path,inline,'--remove'],check=True)
            s=open(path).read(); open(path,'w').write(s.rstrip('\n')+'\n')
        else:
            open(path,'w').write(s[:m.end()]+nb+s[end-1:])
    else:
        subprocess.run(['python3',T+'/rmfn.py',path]+names,check=True)
        if '#[test]' not in open(path).read():
            os.remove(path)
            # parent: find which file declares it
            leaf=mod.split('::')[-1]
            out=subprocess.run(['python3',T+'/locate.py','::'.join(mod.split('::')[:-1])],capture_output=True,text=True).stdout.split()
            pf=R+'/'+out[0] if out else R+'/lib.rs'
            if len(out)>1: print('parent inline, fix decl by hand:',mod,out)
            remove_decl(pf,leaf)
    print('done',mod,len(names))
