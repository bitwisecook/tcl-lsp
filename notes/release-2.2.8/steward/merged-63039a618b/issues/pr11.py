# rep.py NEW OLD: steward replay of the issues of pull request 11; each case: right on NEW? right on OLD?
import time,subprocess,sys,os,re,tempfile
B='/tmp/steward-sets/bin/';sys.path[:0]=['/tmp/steward-sets/run/wlsp'];import lsp
D=tempfile.mkdtemp(prefix='steward-rep9');n=0;env={**os.environ,'TCL_LIBRARY':''};env.pop('TCL_LIBRARY')
def f(t):
    global n;n+=1;p=f'{D}/p{n}.tcl';open(p,'w').write(t);return p
def tc(v,t):
    p=subprocess.run([f'{B}tclsh{v}',f(t)],capture_output=True,text=True,timeout=30);return p.stdout+('' if p.returncode==0 else 'ERR '+p.stderr.split('\n')[0]+'\n')
def rt(x,b,v,t):
    c=[B+('tclvm-' if x=='vm' else 'run_script-')+b,'--tcl-version',v]
    p=subprocess.run(c+[f(t)],capture_output=True,text=True,timeout=60);return p.stdout+('' if p.returncode==0 else 'ERR '+(p.stderr.strip().split('\n') or [''])[0]+'\n')
def diag(b,t,v='8.6'):
    r=subprocess.run([B+'tcl-'+b,'diag','--dialect','tcl'+v,f(t)],capture_output=True,text=True);assert 'diagnostics=' in r.stdout+r.stderr
    return sorted((int(m[1]),m[2]) for m in re.finditer(r'\.tcl:(\d+):\d+: \w+ +([A-Z]+\d+)',r.stdout))
def opt(b,t,*a):
    o=f(t)+'.out';r=subprocess.run([B+'tcl-'+b,*a,f(t)],capture_output=True,text=True);return r.stdout
R=[]
def add(i,name,test):R.append((i,name,test))
def codes(t,want,no,v='8.6'):return lambda b:(lambda d:all(x in d for x in want) and not any(x in d if isinstance(x,tuple) else x in {c for _,c in d} for x in no))(diag(b,t,v))
def same(t,v,*a):return lambda b:(lambda o:o.strip()!='' and tc(v,o)==tc(v,t))(opt(b,t,*a))
def rts(t,vs=('8.5','8.6','9.0','9.1')):return lambda b:all(rt(x,b,v,t)==tc(v,t) for v in vs for x in ('vm','rs'))
def one(t):return {'main.tcl':t}
# renames 3539 3617
def ren(files,at,new,main='main.tcl',refuse=False):
    def r(b):
        root=tempfile.mkdtemp(prefix='steward-rr');T={};mk=None
        for q,x in files.items():
            if '|' in x:mk=(q,x.index('|'));x=x.replace('|','',1)
            T[q]=x;open(f'{root}/{q}','w').write(x)
        o=subprocess.run([B+'tclsh8.6',main],cwd=root,capture_output=True,text=True);assert o.returncode==0,(at,o.stderr)
        s=lsp.S(b,root)
        for q in T:s.open(q,T[q])
        for q in T:s.settle(q)
        time.sleep(.3);e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(mk[0])},'position':lsp.pos(T[mk[0]],mk[1]),'newName':new});s.close()
        if not e or 'error' in e:return 'refused'
        N=lsp.apply(T,e,s)
        for q in N:open(f'{root}/{q}','w').write(N[q])
        p=subprocess.run([B+'tclsh8.6',main],cwd=root,capture_output=True,text=True);return (p.stdout,p.returncode)==(o.stdout,0)
    return r


K='oo::class create C {method m {} {return hi}}\n'
F=[
('def.cls','proc acc {cls n} {oo::define $cls method $n {} {return acc}}\noo::class create |C {}\nacc C foo\nputs [[C new] foo]\n'),
('def.body','proc acc {cls} {oo::define $cls {method k {} {return kk}}}\noo::class create |C {}\nacc C\nputs [[C new] k]\n'),
('def.meth','proc acc {cls} {oo::define $cls method m {} {return new}}\noo::class create C {method |m {} {return old}}\nacc C\nputs [[C new] m]\n'),
('def.del','proc acc {cls m} {oo::define $cls deletemethod $m}\noo::class create C {method |m {} {return old}; method k {} {return k}}\nputs [[C new] k]\nacc C m\nputs [catch {[C new] m}]\n'),
('def.objd','proc acc {o} {oo::objdefine $o method |zz {} {return z}}\noo::class create C {}\nset o [C new]\nacc $o\nputs [$o zz]\n'),
('def.sub','proc acc {cls} {oo::define $cls superclass B}\noo::class create |B {method b {} {return b}}\noo::class create C {}\nacc C\nputs [[C new] b]\n'),
('glob.body','set |f 1\noo::class create C {if {$::f} {method a {} {return 1}}}\nputs [[C new] a]\n'),
('glob.def','set |f a\noo::class create C {}\noo::define C method $f {} {return 1}\nputs [[C new] a]\n'),
('glob.bare','set |f 1\noo::class create C {method a {} {return $::f}}\nputs [[C new] a]\n'),
('mix.self','oo::class create S {method |inst {} {return i}}\noo::class create C {self mixin S}\nputs [C inst]\n'),
('mix.objd','oo::class create S {method |inst {} {return i}}\noo::class create C {}\noo::objdefine C mixin S\nputs [C inst]\n'),
('mix.plain','oo::class create S {method |inst {} {return i}}\noo::class create C {mixin S}\nputs [[C new] inst]\n'),
('nsev','oo::class create C {variable |z; method g {} {return $z}}\nset o [C new]\nnamespace eval [info object namespace $o] {variable z 3}\nputs [$o g]\n'),
('objvar','oo::class create C {method g {} {my variable n; return $n}}\nset o [C new]\noo::objdefine $o {variable |n; method s {} {set n 4}}\n$o s\nputs [$o g]\n'),
('unk','oo::class create T {method |hi {} {return h}}\noo::class create C {variable t; constructor {} {set t [T new]}; method unknown {m args} {if {$m in {hi}} {return [$t $m]}; return no}}\nputs [[C new] hi]\n'),
('proc.ns','oo::class create C {constructor {} {proc |cnt {x} {return c$x}}; method g {} {return [cnt 1]}}\nputs [[C new] g]\n'),
('clsvar','oo::class create C {classmethod mk {} {return 1}; method a {} {classvariable |m; set m 3}; method b {} {classvariable m; return $m}}\nset c [C new]; $c a; puts [$c b]\n'),
('upv','proc w {n} {upvar 1 $n x; set x 5}\noo::class create C {method a {} {set |v 1; w v; return $v}}\nputs [[C new] a]\n')]
def ren9(t):
    f=ren(one(t),'x','fresh')
    def r(b):
        global TV
        return f(b)
    return r
for k,t in F:
    if k!='clsvar':add(3617,k,ren(one(t),k,'fresh'))
# 3729
def g(k,b,w):add(3729,k,codes('catch {namespace eval :: {%s}}\nputs $a\n'%b,[(2,'W210')] if w else [],[] if w else ['W210']))
for k,b,w in (('cu','catch {unset a}; set a 1',0),('nc','unset -nocomplain a; set a 1',0),('fe','catch {foreach i {1 2} {set a 1}}',0),('un','unset a; set a 1',1),('fe0','foreach i {} {set a 1}',1),('br','foreach i {1 2} {break; set a 1}',1),('co','foreach i {1 2} {continue; set a 1}',1),('ifb','foreach i {1 2} {if {$i} break; set a 1}',1),('ret','return; set a 1',1),('after','set a 1; unset a',1),('op','open /no/such; set a 1',1)):
    g(k,b,w)
    add(3729,'tcl '+k,(lambda b,w:lambda _:(tc('8.6','catch {namespace eval :: {%s}}\nputs [info exists a]\n'%b).strip()=='0')==bool(w))(b,w))
# W308
AB='oo::class create A {method onlya {} {return a}}\noo::class create B {}\n'
for k,t in (('p','proc mk {} {B new}\nset p mk\nproc $p {} {A new}\n'),('ix','proc mk {} {B new}\nproc m[string index k 0] {} {A new}\n'),('fe','proc mk {} {B new}\nforeach p {mk} {proc $p {} {A new}}\n'),('ret','proc mk {} {return [B new]}\nset p mk\nproc $p {} {A new}\n'),('ren','proc mk {} {B new}\nproc mk2 {} {A new}\nrename mk {}\nrename mk2 mk\n')):add(308,k,codes(AB+t+'set o [mk]\nputs [$o onlya]\n',[],['W308']))
add(308,'control',codes(AB+'proc mk {} {B new}\nset o [mk]\nputs [$o onlya]\n',[(5,'W308')],[]))
# 3619: W = must report something on the last line where tclsh fails; right forms must stay without a report of the TclOO codes
O9=[('cb','oo::class create C {method m {} {callback nosuch}; method ok {} {return 1}}\nputs [[C new] m]\n',None),
('fwdbad','oo::class create C {method t {a b} {}; forward f my t 1 2 3}\n[C new] f\n',1),('fwdok','oo::class create C {method t {a b} {return $a$b}; forward f my t 1}\nputs [[C new] f 2]\n',0),
('cmbad','oo::class create C {classmethod k {a} {return $a}}\nC k\n',1),('cmok','oo::class create C {classmethod k {a} {return $a}}\nputs [C k 1]\n',0),
('copybad','proc notobj {} {}\noo::copy notobj\n',1),('copyok','oo::class create C {method m {} {return 1}}\noo::copy C D\nputs [[D new] m]\n',0),
('infoc','proc notobj {} {}\ninfo class methods notobj\n',1),('infosub','oo::class create C {}\ninfo class nosuch C\n',1),('infook','oo::class create C {method q {} {}}\nputs [info class methods C]\n',0),('infopre','oo::class create C {method q {} {}}\nputs [info class meth C]\n',None),
('slot','oo::class create A {}\noo::class create C {}\noo::define C mixin -bogus A\n',1),('slotok','oo::class create A {method x {} {return x}}\noo::class create C {}\noo::define C mixin -append A\nputs [[C new] x]\n',0),
('single','oo::singleton create S {method m {} {return 1}}\nS create x\n',1),('singleok','oo::singleton create S {method m {} {return 1}}\nputs [[S new] m]\n',0)]
def tcloo(t,w):
    def r(b):
        f1=tc('9.0',t);e='ERR' in f1;d=[c for _,c in diag(b,t,'9.0') if c not in('W211','W213','W214','W120','S100','W307')]
        if w is not None and e!=bool(w):return f'tclsh {f1[:70]!r}'
        return bool(d)==e or f'diag {d} tclsh {f1[:60]!r}'
    return r
for k,t,w in O9:add(3619,k,tcloo(t,w))
if __name__=='__main__':
    from concurrent.futures import ThreadPoolExecutor
    N,O=sys.argv[1:3];only=set(map(int,sys.argv[3:]))
    def do(r):
        x=[]
        for b in (N,O):
            try:x.append(r[2](b))
            except Exception as e:x.append(repr(e)[:90])
        return r[0],r[1],*x
    Q=[r for r in R if not only or r[0] in only];Z=[do(r) for r in Q if r[0]==0]
    with ThreadPoolExecutor(6) as e:Z+=list(e.map(do,[r for r in Q if r[0]!=0]))
    for i in sorted({z[0] for z in Z}):
        q=[z for z in Z if z[0]==i];ok=lambda k:sum(z[k] is True for z in q);print(i,len(q),'right',N,ok(2),O,ok(3),'refused',N,sum(z[2]=='refused' for z in q),O,sum(z[3]=='refused' for z in q),[(z[1],z[2]) for z in q if z[2] not in(True,'refused')][:6])
