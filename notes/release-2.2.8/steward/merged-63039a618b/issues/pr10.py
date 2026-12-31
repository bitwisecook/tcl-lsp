# rep.py NEW OLD: steward replay of the issues of pull request 10; each case: right on NEW? right on OLD?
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

# 3715
for v,w in (('8.4',0),('8.5',0),('8.6',0),('9.0',1)):add(3715,'vwait '+v,(lambda v,w:lambda b:any(c=='W304' for _,c in diag(b,'set v go\nafter 0 {set ::go 1}\nvwait $v\n',v))==bool(w))(v,w))
for v,w in (('8.4',0),('8.5',0),('8.6',1)):add(3715,'load '+v,(lambda v,w:lambda b:any(c=='W304' for _,c in diag(b,'set v [gets stdin]\nload $v\n',v))==bool(w))(v,w))
# 3718
for k,t in (('set','proc p {} {set {a$b} [expr {1+2}]; puts [set {a$b}]}\np\n'),('append','proc p {} {set {a$b} 1; append {a$b} x; puts [set {a$b}]}\np\n'),('incr','proc p {} {set {a$b} 1; incr {a$b} 2; puts [set {a$b}]}\np\n'),('sp','proc p {} {set {a b} [expr {1+2}]; puts [set {a b}]}\np\n'),('br','proc p {} {set {a[b]} [expr {1+2}]; puts [set {a[b]}]}\np\n')):
    for a in (('opt','--dialect','tcl8.6'),('opt','--profile','full','--dialect','tcl8.6'),('minify','--aggressive')):add(3718,k+' '+' '.join(a[:3]),same(t,'8.6',*a))
# 3734
P1='proc pick {x} {return zz}\nset ::zz 1\n'
for l in ('puts [set [pick a]]','puts [set b[pick a]]','puts [info exists [pick a]]','puts [set [pick a](m)]'):add(3734,l,codes(P1+'proc p {} {\n '+l+'\n}\n',[],['W210']))
for m in ('-glob','-regexp','-exact'):add(3734,'switch '+m,codes('proc p {line} {\n switch %s -- $line {\n  "a*" {\n   set code [catch {foo} err]\n   puts $err\n  }\n  default {}\n }\n}\n'%m,[],['W210']))
add(3734,'macro',codes('package require snit\nsnit::macro mm {method var} {\n proc $method {args} [string map [list @v@ $var] {puts @v@}]\n}\n',[],['W210']))
add(3734,'control',codes('proc p {line} {\n switch -glob -- $line {\n  "a*" {\n   puts $err\n  }\n }\n}\n',[(2,'W210')],[]))
# 3736
TT='package require tcltest\nnamespace import ::tcltest::*\n'
T=('T100','T102')
add(3736,'makeFile',codes(TT+'set p [makeFile {puts [read stdin]} cat]\ntest e {r} -body {\n    exec tclsh $p\n} -result {}\n',[],T))
add(3736,'tolower',codes('set f [open x]\nset q [string tolower {puts [read $f]}]\nexec $q\n',[],T))
add(3736,'proc',codes('set f [open x]\nproc id {s} {return $s}\nset q [id {puts [read $f]}]\nexec $q\n',[],T))
add(3736,'cleanup',codes(TT+'test z-1 {s} -setup {\n    set d [zlib stream gunzip]\n} -body {\n    $d get\n} -cleanup {\n    $d close\n} -result {}\ntest z-2 {v} -body {\n    set f [open x rb]\n    set d [read $f]\n    close $f\n} -result {}\n',[],T))
for k,t in (('body',TT+'test a {b} -body {\n set d [read stdin]; exec $d\n} -result {}\n'),('real','set f [open x]\nset q [string tolower [read $f]]\nexec $q\n'),('top','set d [read stdin]\nexec $d\n')):add(3736,'keeps '+k,(lambda t:lambda b:any(c in T for _,c in diag(b,t)))(t))
# 3741
def fm(t,want):return lambda b:opt(b,t,'format')==want
def fk(t):return lambda b:(lambda o:all(any(l.split(';#')[0].strip()==x.split(';#')[0].strip() and ';#' in l for l in o.split('\n')) for x in t.split('\n') if ';#' in x))(opt(b,t,'format'))
e='set slit 2 ;# must be even\nset fall_ms 520\n\nproc wait {ms} {\n    after $ms ;# milliseconds\n    return $ms\n}\n'
add(3741,'issue',fm(e,e))
for k,t in (('if','if {1} {\n    set a 1 ;# one\n    set b 2 ;# two\n}\n'),('two','set a 1; set b 2 ;# both\nset c 3\n'),('brace','if {1} {\n    puts a\n} ;# end if\nset b 1\n'),('switch','switch $x {\n    a {\n        puts 1 ;# first\n    }\n}\n'),('last','set a 1 ;# end')):add(3741,k,lambda b,t=t:(lambda o:all(re.search(r'\S[^\n]*;\s*#\s*'+re.escape(x),o) for x in re.findall(r';#\s*(.*)',t)))(opt(b,t,'format')))
# 3692
for k,t in (('evlist','proc |work a {puts $a}\nforeach c {{work a}} {eval $c}\n'),('exp','proc |work a {puts $a}\n{*}[list work a]\n'),('evq','proc |work a {puts $a}\neval "work a"\n'),('pre','proc |work a {puts $a}\nproc d {{f work}} {{*}$f a}\nd\n'),('up','proc inc {n} {upvar 1 $n x; incr x}\nproc p {|val} {inc val; puts $val}\np 1\n'),('data','namespace eval box {proc get {} {return g}}\nset n box; puts [${n}::get]\nputs [info procs |box::*]\n'),('alias','namespace eval e {proc |work a {puts $a}; namespace export *; namespace ensemble create}\ninterp alias {} go {} e work a\ngo\n'),('ens','namespace eval |n {proc work {} {puts w}; namespace export *; namespace ensemble create}\nn work\n'),('dw','proc f {|val} {\n set val {k 1}; dict with val {puts $k}\n}\nf 3\n'),('nsup','namespace eval box {variable |cnt 1}\nproc p {} {namespace upvar box cnt c; puts $c}\np\n'),('glob','set |val 1\nproc p {} {global val; puts $val}\np\n')):add(3692,k,ren(one(t),k,'fresh'))
add(3692,'taken',ren(one('proc |old {} {puts o}\nproc fresh {} {puts f}\nold\nfresh\n'),'taken','fresh'))
add(3692,'param taken',ren(one('proc f {|val {fresh 1}} {puts $val$fresh}\nf 3\n'),'pt','fresh'))
add(3692,'export 2 files',ren({'lib.tcl':'namespace eval q {namespace export |work; proc work {} {puts w}}\n','main.tcl':'source lib.tcl\nq::work\nnamespace import q::work\nwork\n'},'x','fresh'))
add(3692,'var 2 files',ren({'main.tcl':'proc p {} {global |val; puts $val}\nsource lib.tcl\np\n','lib.tcl':'set val 3\n'},'x','fresh'))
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
