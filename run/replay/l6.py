# l6.py BUILD...: editor, rewrite and hang issues of pull request 6; a renamed program must print the same
import subprocess,sys,os,re
sys.path.insert(0,'/tmp/steward-sets/run/wlsp');import lsp
B=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/bin/');TI='package require tcltest\nnamespace import ::tcltest::*\n'
def sh(d,f):
    r=subprocess.run([B+'tclsh8.6',f],cwd=d,capture_output=True,text=True,timeout=20);return r.stdout,r.returncode
def at(t,sub,k=0,o=0):
    i=-1
    for _ in range(k+1):i=t.index(sub,i+1)
    return i+o
ALIAS='namespace eval src {proc p {} {return src}; namespace export p}\nproc other {} {return other}\nproc third {} {return third}\nnamespace eval dst {namespace import ::src::p}\ninterp alias {} ::dst::p {} ::other\nputs [dst::p]\ninterp alias {} ::dst::p {} ::third\n'
M='proc p {} {return old}\nputs [p]\nrename p oldp\nproc p {} {return new}\nputs [p][oldp]\n';C='source m.tcl\nputs [p][oldp]\n'
IM='namespace eval n {proc p {} {return OLD}; namespace export p}\nnamespace import ::n::p\nputs [p]\nrename n::p n::old\nnamespace eval n {proc p {} {return NEW}}\nputs [p]\nputs [n::p]\n'
CMD='proc obj {args} {return $args}\nproc p {o} {\n    $o a\n    puts $o\n    [$o b] c\n    set x [$o d]\n    $o e $o\n    {*}$o f\n    list $o g\n    puts [subst {$o}]\n    set a($o) 1; puts $a($o)\n}\ninterp alias {} b {} obj\nputs [catch {p obj} m]:$m\n'
def main(b):
    out=[]
    def S(files):
        d=f'/tmp/steward-l6/{b}-{len(out)}';subprocess.run(['rm','-rf',d]);os.makedirs(d)
        for f,t in files.items():open(f'{d}/{f}','w').write(t)
        s=lsp.S(b,d,{'dialect':'tcl8.6'})
        for f,t in files.items():s.open(f,t)
        for f in files:s.settle(f)
        return s
    def refs(files,f,o):
        s=S(files);r=s.rq('textDocument/references',{'textDocument':{'uri':s.u(f)},'position':lsp.pos(files[f],o),'context':{'includeDeclaration':True}});s.close()
        r=r.get('result',r) if isinstance(r,dict) else r
        return sorted((x['uri'].split('/')[-1],x['range']['start']['line']+1,x['range']['start']['character']) for x in r or [])
    def ren(n,files,f,o,new,run=None):
        s=S(files);e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(f)},'position':lsp.pos(files[f],o),'newName':new});d=s.root
        if not e or 'error' in e:out.append((n,'refused',str(e)[:160]));s.close();return
        X=lsp.apply(dict(files),e,s);s.close();w=sh(d,run or f)
        for g,t in X.items():open(f'{d}/{g}','w').write(t)
        g=sh(d,run or f);out.append((n,'ok' if g==w and X!=files else 'WRONG',(w,g) if g!=w else ''))
    def chk(n,c,x=''):out.append((n,'ok' if c else 'WRONG',x if not c else ''))
    r=refs({'x.tcl':ALIAS},'x.tcl',at(ALIAS,'proc p')+5);chk('3196 alias',not any(l==6 for _,l,_ in r),r)
    r=refs({'m.tcl':M,'c.tcl':C},'m.tcl',at(M,'proc p',1)+5);chk('3569 refs 2nd p',('c.tcl',2,6) in r and ('c.tcl',2,9) not in r and ('m.tcl',2,6) not in r,r)
    r=refs({'m.tcl':M,'c.tcl':C},'c.tcl',at(C,'[p')+1);chk('3569 refs from c',('m.tcl',4,5) in r and ('m.tcl',1,5) not in r and not any(c==9 for _,_,c in r),r)
    ren('3569 rename 1st',{'m.tcl':M,'c.tcl':C},'m.tcl',at(M,'proc p')+5,'fresh','c.tcl');ren('3569 rename from c',{'m.tcl':M,'c.tcl':C},'c.tcl',at(C,'[p')+1,'fresh','c.tcl')
    t=TI+'proc near {e a} {return 1}\ncustomMatch close near\ntest a-1 {} -body {list x} -match close -result y\ncleanupTests\n';ren('3600 rename near',{'x.tcl':t},'x.tcl',at(t,'near'),'fresh')
    t=TI+'test a-1 {} -bo\n';s=S({'x.tcl':t});e=s.rq('textDocument/completion',{'textDocument':{'uri':s.u('x.tcl')},'position':lsp.pos(t,at(t,'-bo')+3)});chk('3600 completion','-body' in str(e),str(e)[:200]);s.close()
    t=TI+'customMatch close near\n';s=S({'x.tcl':t});e=s.rq('textDocument/signatureHelp',{'textDocument':{'uri':s.u('x.tcl')},'position':lsp.pos(t,at(t,'close')+3)});chk('3600 signature','label' in str(e),str(e)[:200]);s.close()
    t=TI+'proc helper {x} {return $x}\ntest a-1 {} {\n    -body {helper 1}\n    -result 1\n}\ncleanupTests\n';ren('3601 rename helper',{'x.tcl':t},'x.tcl',at(t,'helper'),'fresh')
    ren('3606 command word',{'x.tcl':CMD},'x.tcl',at(CMD,'{o}')+1,'fresh');t='set c lindex\nputs [$c {a b} 0]\n';ren('3606 top',{'x.tcl':t},'x.tcl',4,'fresh')
    for n,x in {'plain':'unset v','nocomplain':'unset -nocomplain v','if':'if 1 {unset v}','two':'set w 1; unset w v'}.items():
        t='proc p {} {\n    set v 1\n    puts $v\n    '+x+'\n    puts [info exists v]\n}\np\n';ren('3630 '+n,{'x.tcl':t},'x.tcl',at(t,'set v')+4,'zz')
    t='proc p {} {\n    set a(x) 1\n    puts $a(x)\n    unset a(x)\n    puts [array size a]\n    unset a\n}\np\n';ren('3630 array',{'x.tcl':t},'x.tcl',at(t,'a(x)'),'zz')
    r=refs({'x.tcl':IM},'x.tcl',at(IM,'proc p',1)+5);chk('3649 import',not any(l in (2,3,6) for _,l,_ in r) and any(l==7 for _,l,_ in r),r)
    def opt(t,extra=()):
        f='/tmp/steward-l6/o.tcl';open(f,'w').write(t);r=subprocess.run([B+'tcl-'+b,'opt',*extra,'--dialect','tcl8.6',f],capture_output=True,text=True,timeout=30).stdout;open(f+'.o','w').write(r);return sh('/tmp/steward-l6',f)==sh('/tmp/steward-l6',f+'.o'),r
    for x in ('$b+0','+$b','$b*1','$b-0'):
        for p in ((),('--profile','aggressive')):e,r=opt('proc p {} {set b true; set c [expr {'+x+'}]; return $c}\nputs [catch p m]:$m\n',p);chk(f'3682 {x} {len(p)}',e)
    e,r=opt('package require tcltest\n::tcltest::test t d -body {\n    set x [expr {1 + 2}]\n    return $x\n} -result 3\n::tcltest::cleanupTests\n');chk('3548 opt',e and '1 + 2' not in r.split('# ---')[0],r[:200])
    f='/tmp/steward-l6/walk.tcl';open(f,'w').write('proc walk {dir n} {\n    if {$n == 0} { return }\n    walk [file normalize $dir] [expr {$n - 1}]\n    walk $n 0\n}\nwalk /tmp 3\n');n=0
    for _ in range(int(os.environ.get('N','40'))):
        for c in ('diag','opt'):
            try:subprocess.run([B+'tcl-'+b,c,f],capture_output=True,timeout=8)
            except subprocess.TimeoutExpired:n+=1
        if n>2:break
    chk('3699 ends',n==0,n)
    print('==',b,len(out),'cases, not ok',sum(x[1]!='ok' for x in out))
    for x in out:
        if x[1]!='ok':print('  ',str(x)[:420])
for b in sys.argv[1:]:main(b)
