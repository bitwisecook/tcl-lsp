"""wunrel: renames in a folder that also holds unrelated scripts: python3 p.py SERVER 8.6     SEED, N, J, KIND=proc|oo|link
proc, oo: a random program (wname, woren) is renamed alone, then again beside 3 others in the same folder (own subfolder each).
BREAK: any script of the folder prints something else. NEEDLESS: ok alone, refused beside the others. OTHER EDITS: another set of edits.
link: hand-written folders in which the scripts belong together in a way that is hard to see, so BREAK is the only question."""
import sys,os,re,random,pathlib,tempfile,shutil,collections
from concurrent.futures import ThreadPoolExecutor
H=os.path.dirname(os.path.abspath(__file__));KIND=os.environ.get('KIND','proc');SEED=int(os.environ.get('SEED','1'));N=int(os.environ.get('N','12'))
sys.path.insert(0,H+('/../woren' if KIND=='oo' else '/../wname'));os.environ['N']=str(N*4)
if KIND!='link':
    import gen
import renlib as L,subprocess
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
S,V=sys.argv[1:3];new='zfresh'
def runall(fs,mains):
    d=tempfile.mkdtemp()
    try:
        for f,t in fs.items():pathlib.Path(d,f).parent.mkdir(parents=True,exist_ok=True);pathlib.Path(d,f).write_text(t)
        o=[]
        for m in mains:
            try:r=subprocess.run(['tclsh'+V,f'{d}/{m}'],capture_output=True,text=True,timeout=20,cwd=d);o.append((r.returncode,re.sub(r'(::oo::Obj)\d+','OBJ',r.stdout.replace(d,'D')),r.stderr.split('\n')[0].replace(d,'D')))
            except subprocess.TimeoutExpired:o.append((99,'',''))
        return o
    finally:shutil.rmtree(d,ignore_errors=True)
def rel(f,root,fs):
    f=f.replace('file://','')
    if f.startswith('/'):f=os.path.relpath(os.path.realpath(f),os.path.realpath(root))
    if f not in fs:
        c=[g for g in fs if g.endswith('/'+f)];assert len(c)==1,(f,list(fs));f=c[0]
    return f
def rename(fs,where,words):
    """edits or refusal for every place of every word in the files `where`"""
    root=pathlib.Path(tempfile.mkdtemp());out={}
    try:
        for f,t in fs.items():(root/f).parent.mkdir(parents=True,exist_ok=True);(root/f).write_text(t)
        with T.LspSession(root,pathlib.Path(S),60) as s:
            for f in where:
                u=s.open(root/f,'tcl'+V);t=fs[f]
                for w in words:
                    for m in re.finditer(rf'(?<![\w-]){re.escape(w)}(?![\w-])',t):
                        l=t.count('\n',0,m.start());c=m.start()-(t.rfind('\n',0,m.start())+1);r=T.op_rename(s,u,{'line0':l,'col0':c},new)
                        out[w,f,l+1,c+1]=('refused',r['error'][:200].replace(str(root),'D')) if r.get('error') else ('none',) if not r['locations'] else ('edits',tuple(sorted((rel(e['file'],root,fs),e['line0'],e['col0'],e['end_col0'],e['new_text']) for e in r['locations'])))
    finally:shutil.rmtree(root,ignore_errors=True)
    return out
def apply(fs,ed):
    o=dict(fs);assert all(e[0] in fs for e in ed)
    for f in fs:
        l=fs[f].split('\n')
        for e in sorted((e for e in ed if e[0]==f),key=lambda e:e[1:3],reverse=True):l[e[1]]=l[e[1]][:e[2]]+e[4]+l[e[1]][e[3]:]
        o[f]='\n'.join(l)
    assert o!=fs,'no edit applied'
    return o
def differs(a,b,words):
    n=lambda o,w:[tuple(re.sub(rf'(?<!\w){new}(?!\w)',w,x) if isinstance(x,str) else x for x in r) for r in o]
    return all(n(a,w)!=n(b,w) for w in words)
def judge(fs,mains,res,words,base,seen):
    out={}
    for k,r in res.items():
        if r[0]!='edits':out[k]=r[0];continue
        if r[1] not in seen:seen[r[1]]='BREAK' if differs(runall(apply(fs,r[1]),mains),base,words) else 'ok'
        out[k]=seen[r[1]]
    return out
def pair(i):
    ks=sorted(L.P);R=random.Random(SEED*1000+i);pick=[ks[i*4+j] for j in range(4)] if len(ks)>=i*4+4 else R.sample(ks,4)
    fs={};mains=[];words=L.P[pick[0]][1]
    for d,k in zip('abcd',pick):fs|={f'{d}/{f}':t for f,t in L.P[k][0].items()};mains.append(d+'/main.tcl')
    own={f:t for f,t in fs.items() if f[0]=='a'};b1=runall(own,mains[:1]);b4=runall(fs,mains)
    if b1[0][0]:return pick,None,None,None,None,fs
    x,y=rename(own,sorted(own),words),rename(fs,sorted(own),words);return pick,x,y,judge(own,mains[:1],x,words,b1,{}),judge(fs,mains,y,words,b4,{}),fs
P0='proc work {a} {return w$a}\nproc other {} {return [work 2]}\n';U='puts [work 1]\nputs [other]\n';D='[file dirname [info script]]'
OW='oo::class create C {method work {a} {return m$a}}\n';OU='puts [[C new] work 1]\n'
def links():
    G={}
    for n,(p,u) in {'proc':(P0,U),'oo':(OW,OU)}.items():
        g=lambda k,mains,**f:G.__setitem__(f'{n}.{k}',({a.replace('__','/').replace('_tcl','.tcl'):t for a,t in f.items()},mains))
        g('shared',['a.tcl','b.tcl'],lib_tcl=p,a_tcl=f'source [file join {D} lib.tcl]\n'+u,b_tcl=f'source [file join {D} lib.tcl]\n'+u)
        g('var',['a.tcl'],lib_tcl=p,a_tcl=f'set f [file join {D} lib.tcl]\nsource $f\n'+u)
        g('name',['a.tcl'],lib_tcl=p,a_tcl=f'set n lib\nsource [file join {D} $n.tcl]\n'+u)
        g('loop',['a.tcl'],lib_tcl=p,a_tcl=f'foreach n {{lib}} {{source [file join {D} $n.tcl]}}\n'+u)
        g('glob',['a.tcl'],lib__x_tcl=p,a_tcl=f'foreach f [glob -directory [file join {D} lib] *.tcl] {{source $f}}\n'+u)
        g('proc',['a.tcl'],lib_tcl=p,a_tcl=f'set dir {D}\nproc load_ f {{uplevel #0 [list source [file join $::dir $f]]}}\nload_ lib.tcl\n'+u)
        g('pkg',['a.tcl'],pk__lib_tcl='package provide lib 1\n'+p,pk__pkgIndex_tcl='package ifneeded lib 1 [list source [file join $dir lib.tcl]]\n',a_tcl=f'lappend auto_path [file join {D} pk]\npackage require lib\n'+u)
        g('main2',['a.tcl'],lib_tcl=f'source [file join {D} low.tcl]\n',low_tcl=p,a_tcl=f'source [file join {D} lib.tcl]\n'+u)
        g('up',['bin/a.tcl'],lib__l_tcl=p,bin__a_tcl=f'source [file join {D} .. lib l.tcl]\n'+u)
        g('updir',['bin/a.tcl'],lib__l_tcl=p,bin__a_tcl=f'set root [file dirname {D}]\nsource $root/lib/l.tcl\n'+u)
        g('late',['a.tcl'],a_tcl=f'proc go {{}} {{\nuplevel #0 [list source [file join [file dirname [file normalize $::argv0]] lib.tcl]]\n}}\ngo\n'+u,lib_tcl=p)
        g('back',['a.tcl'],a_tcl=p+f'source [file join {D} use.tcl]\n',use_tcl=u)
        g('backvar',['a.tcl'],a_tcl=p+f'set f use\nsource [file join {D} $f.tcl]\n',use_tcl=u)
        g('exec',['a.tcl'],a_tcl=f'puts [exec [info nameofexecutable] [file join {D} b.tcl]]\n',b_tcl=p+u)
        g('interp',['a.tcl'],a_tcl=f'interp create k\nk eval [list source [file join {D} lib.tcl]]\nputs [k eval {{{u.split(chr(10))[0][5:]}}}]\n'.replace('[k eval {[','[k eval {').replace(']}]','}]'),lib_tcl=p)
        g('eval',['a.tcl'],a_tcl=f'set h [open [file join {D} lib.tcl]]\neval [read $h]\nclose $h\n'+u,lib_tcl=p)
        g('autoidx',['a.tcl'],pk__tclIndex='# Tcl autoload index file, version 2.0\nset auto_index(work) [list source [file join $dir lib.tcl]]\nset auto_index(C) [list source [file join $dir lib.tcl]]\nset auto_index(other) [list source [file join $dir lib.tcl]]\n',pk__lib_tcl=p,a_tcl=f'lappend auto_path [file join {D} pk]\n'+u)
        for k in [k for k in G if k.startswith(n+'.')]:   # the same with two unrelated scripts beside it
            f,m=G[k];G[k+'+']=({**f,'z1.tcl':p.replace('w$a','z$a')+u,'z2.tcl':'proc work {} {return 0}\nset n work\nputs [$n]\nputs [eval $n]\n'},m+['z1.tcl','z2.tcl'])
    return G
def main():
    J=int(os.environ.get('J','4'))
    with ThreadPoolExecutor(J) as e:
        if KIND=='link':
            G=links();tot=collections.Counter()
            def one(k):
                fs,m=G[k];b=runall(fs,m)
                if any(x[0] for x in b):return k,'BASE '+str([x[2] for x in b]),{},{}
                r=rename(fs,sorted(f for f in fs if f.endswith('.tcl') and not f.endswith('pkgIndex.tcl')),['work']);return k,'',r,judge(fs,m,r,['work'],b,{})
            for k,x,r,j in e.map(one,G):
                if x:print(k,x)
                tot.update(j.values());c=collections.Counter(j.values())
                print(f'{k:16}',dict(c));[print('   BREAK',*a,r[a][1]) for a in j if j[a]=='BREAK']
            print('TOTAL',len(G),dict(tot));return
        t=collections.Counter();why=collections.Counter();ex={}
        for i,(pick,x,y,jx,jy,fs) in enumerate(e.map(pair,range(N))):
            if x is None:t['base fails']+=1;continue
            for k in x:
                t[f'{jx[k]} -> {jy[k]}']+=1
                if jy[k]=='BREAK' and jx[k]!='BREAK':print('NEW BREAK',pick,*k,y[k][1])
                if jy[k]=='refused' and jx[k]=='ok':
                    q=re.sub(r'\d+','N',re.sub(r"(['`\"])[^'`\"]*\1",'Q',y[k][1]))[:130];why[q]+=1;ex.setdefault(q,(pick,k,y[k][1]))
                if x[k][0]==y[k][0]=='edits' and x[k]!=y[k]:t['OTHER EDITS']+=1;print('OTHER EDITS',pick,*k,sorted(set(y[k][1])^set(x[k][1]))[:4])
        print('TOTAL',N,'folders, alone -> beside others',dict(t))
        for q,n in why.most_common(12):print('NEEDLESS',n,q,'|',*ex[q])
main()
