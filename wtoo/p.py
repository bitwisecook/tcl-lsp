# wtoo/p.py BUILD [RELEASE]: rename TclOO names through the language server; the program must print the same afterwards, or the rename must be refused.
# A program: {decl} defines, {use} uses. MARK: the text «name» is where the rename starts (the marks are removed). New name: 'fresh' or one that clashes.
import sys,os,subprocess,itertools,collections,re
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','wlsp'))
import lsp
B=sys.argv[1];V=sys.argv[2] if len(sys.argv)>2 else '8.6';R='/tmp/steward-sets'
T=f'{R}/bin/tclsh{V}'
DECL={
'plain':'oo::class create C {\n    variable n\n    constructor {} {set n 1}\n    method «go» {{x 2}} {incr n $x; return $n}\n    method other {} {return other}\n}\n',
'define':'oo::class create C {\n    variable n\n    constructor {} {set n 1}\n    method other {} {return other}\n}\noo::define C method «go» {{x 2}} {incr n $x; return $n}\n',
'defbody':'oo::class create C {\n    variable n\n    constructor {} {set n 1}\n    method other {} {return other}\n}\noo::define C {\n    method «go» {{x 2}} {incr n $x; return $n}\n}\n',
'mixin':'oo::class create M {\n    variable n\n    method «go» {{x 2}} {incr n $x; return $n}\n}\noo::class create C {\n    mixin M\n    variable n\n    constructor {} {set n 1}\n    method other {} {return other}\n}\n',
'super':'oo::class create P {\n    variable n\n    method «go» {{x 2}} {incr n $x; return $n}\n}\noo::class create C {\n    superclass P\n    variable n\n    constructor {} {set n 1}\n    method other {} {return other}\n}\n',
'ovr':'oo::class create P {\n    variable n\n    method go {{x 2}} {incr n $x; return $n}\n}\noo::class create C {\n    superclass P\n    variable n\n    constructor {} {set n 1}\n    method «go» {{x 2}} {return <[next $x]>}\n    method other {} {return other}\n}\n',
'fwd':'oo::class create C {\n    variable n\n    constructor {} {set n 1}\n    method real {{x 2}} {incr n $x; return $n}\n    forward «go» my real\n    method other {} {return other}\n}\n',
}
USE={
'inst':'set o [C new]\nputs [$o go 3]\nputs [$o go]\n',
'named':'C create obj\nputs [obj go 3]\n',
'my':'oo::define C method call {} {return [my go 4]}\nputs [[C new] call]\n',
'self':'oo::define C method call {} {return [[self] go 4]}\nputs [[C new] call]\n',
'computed':'set m go\nset o [C new]\nputs [$o $m 3]\n',
'list':'set o [C new]\nset cmd [list $o go 3]\nputs [{*}$cmd]\n',
'after':'set o [C new]\nafter 0 [list $o go 3]\nafter 5 {set done 1}\nvwait done\nputs [$o go]\n',
'mymeth':'oo::define C method cb {} {return [namespace code {my go 5}]}\nputs [eval [[C new] cb]]\n',
'export':'oo::define C unexport go\nset o [C new]\nputs [catch {$o go} e]\noo::define C export go\nputs [$o go]\n',
'filter':'oo::define C {\n    method log args {puts <[lindex [self target] 1]>; next {*}$args}\n    filter log\n}\nputs [[C new] go]\n',
'info':'puts [lsort [info class methods C]]\nset o [C new]\nputs [$o go]\n',
'infodef':'puts [catch {info class definition C go} d]:[llength $d]\nputs [[C new] go]\n',
'unknown':'oo::define C method unknown {m args} {return ?$m}\nset o [C new]\nputs [$o go][$o nix]\n',
'delete':'set o [C new]\nputs [$o go]\ncatch {oo::define C deletemethod go}\nputs [catch {$o go}]\n',
'renmeth':'set o [C new]\ncatch {oo::define C renamemethod go went}\nputs [catch {$o go}][catch {$o went}]\n',
'objdef':'set o [C new]\noo::objdefine $o method go {{x 9}} {return obj$x-[next 1]}\nputs [$o go]\n',
'proc':'proc use {o} {return [$o go 7]}\nputs [use [C new]]\n',
'dict':'set d [dict create a [C new]]\nputs [[dict get $d a] go 3]\n',
'arr':'set a(1) [C new]\nputs [$a(1) go 3]\n',
'other':'oo::class create D {method go {} {return D}}\nputs [[D new] go][[C new] go]\n',
'string':'set o [C new]\nputs "go: [$o go]"\nset s {go}\nputs $s\n',
'evalstr':'set o [C new]\nputs [eval "$o go 3"]\n',
'uplevel':'set o [C new]\nproc w s {uplevel 1 $s}\nputs [w {$o go 3}]\n',
'trace':'set o [C new]\ntrace add variable t write [list apply {{o args} {puts [$o go]}} $o]\nset t 1\n',
'copy':'set o [C new]\nset p [oo::copy $o]\nputs [$p go][$o go]\n',
'sub':'oo::class create S {superclass C; method go {{x 1}} {return S[next $x]}}\nputs [[S new] go]\n',
'alias':'set o [C new]\ninterp alias {} doit {} $o go\nputs [doit 5]\n',
'foreach':'set o [C new]\nforeach m {go other} {puts [$o $m]}\n',
}
VARS={
'vplain':('oo::class create C {\n    variable «n»\n    constructor {} {set n 1}\n    method go {} {incr n; return $n}\n    method str {} {return "n=$n [set n]"}\n}\n',{
 'use':'set o [C new]\nputs [$o go][$o str]\n',
 'ns':'set o [C new]\nputs [$o go]\nputs [set [info object namespace $o]::n]\n',
 'varname':'oo::define C method ref {} {return [my varname n]}\nset o [C new]\nputs [set [$o ref]]\n',
 'upv':'oo::define C method up {} {my variable n; upvar 0 n q; incr q; return $n}\nputs [[C new] up]\n',
 'myvar':'oo::define C method mv {} {my variable n; return $n}\nputs [[C new] mv]\n',
 'sub':'oo::class create S {superclass C; variable n; method peek {} {return $n}}\nputs [[S new] peek]\n',
 'subno':'oo::class create S {superclass C; method peek {} {set n 5; return $n}}\nset s [S new]\nputs [$s peek][$s go]\n',
 'infov':'puts [info class variables C]\nputs [[C new] go]\n',
 'infoe':'oo::define C method ex {} {return [info exists n][info exists z]}\nputs [[C new] ex]\n',
 'arr':'oo::define C {variable a; method ar {} {set a(n) 1; return $a(n)[array names a]}}\nputs [[C new] ar]\n',
 'param':'oo::define C method pa {n2} {set n $n2; return $n}\nputs [[C new] pa 4]\n',
 'global':'set n G\nputs [[C new] go]$n\n',
 'trace':'oo::define C method tr {} {trace add variable n write {apply {args {puts [lindex $args 0]}}}; incr n}\nputs [[C new] tr]\n',
 'lapp':'oo::define C method la {} {lappend n x; foreach n $n {}; return $n}\nputs [[C new] la]\n'})}
CLS={
'cplain':('oo::class create «C» {\n    method go {} {return [info object class [self]]-ok}\n    self method make {} {return [my new]}\n}\n',{
 'new':'puts [string match *ok [[C new] go]]\n',
 'make':'puts [string match *ok [[C make] go]]\n',
 'print':'puts [[C new] go]\n',
 'sup':'oo::class create S {superclass C}\nputs [string match *ok [[S new] go]]\n',
 'def':'oo::define C method z {} {return z}\nputs [[C new] z]\n',
 'isa':'puts [info object isa typeof [C new] C]\n',
 'inst':'C create x\nputs [llength [info class instances C]]\n',
 'computed':'set k C\nputs [string match *ok [[$k new] go]]\n',
 'destroy':'C destroy\nputs [info commands C]|\n',
 'full':'puts [string match *ok [[::C new] go]]\n',
 'nsp':'namespace eval q {proc f {} {return [string match *ok [[C new] go]]}}\nputs [q::f]\n',
 'mix':'oo::class create D {mixin C}\nputs [string match *ok [[D new] go]]\n'})}
P={}
for d,u in itertools.product(DECL,USE):P[f'm.{d}.{u}']=(DECL[d]+USE[u],('fresh','other','n','went'))
for g in (VARS,CLS):
    for d,(t,U) in g.items():
        for u,x in U.items():P[f'{d}.{u}']=(t+x,('fresh','q','D') if d=='cplain' else ('fresh','q','a','x'))
def tc(t,k):
    p=f't/{k}.tcl';open(p,'w').write(t)
    try:r=subprocess.run([T,p],capture_output=True,text=True,timeout=10)
    except subprocess.TimeoutExpired:return 'timeout'
    return r.stdout,r.returncode
if __name__=='__main__':
    os.makedirs('t',exist_ok=True);C=collections.Counter();bad=[];ref=collections.defaultdict(list);skip=0
    r=f'/tmp/steward-wtoo/{B}-{V}';os.makedirs(r,exist_ok=True)
    s=lsp.S(B,r,{'dialect':'tcl'+V});N=0
    for k,(t,names) in P.items():
        o=t.index('«');t=t.replace('«','').replace('»','');w=tc(t,f'{V}-{k}')
        if w=='timeout' or w[1]:skip+=1;print('   original fails',k) if skip<9 else 0;continue
        for nn in names:
            if re.search(r'\b'+nn+r'\b',t[o:o+len(nn)]):continue
            N+=1;f=f'f{N}.tcl';s.open(f,t);s.settle(f)
            e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(f)},'position':lsp.pos(t,o),'newName':nn})
            if s.dead:print('SERVER DIED',k,nn);sys.exit(1)
            if not e or 'error' in e or 'timeout' in e:
                C['refused']+=1;ref[nn if nn!='fresh' else 'FRESH '+k.split('.')[-1]].append((k,(e or {}).get('error','null')));s.nt('textDocument/didClose',{'textDocument':{'uri':s.u(f)}});continue
            x=lsp.apply({f:t},e,s)[f];g=tc(x,f'{V}-{k}-{nn}-{B}')
            if x==t:C['no change']+=1;bad.append((k,nn,'no change'))
            elif g!=w:C['wrong']+=1;bad.append((k,nn,w,g))
            else:C['same']+=1
            s.nt('textDocument/didClose',{'textDocument':{'uri':s.u(f)}})
    print(V,B,len(P),'programs, original fails',skip,dict(C))
    for b in bad[:60]:print('  ',b)
    for n in ref:print('  refused',n,len(ref[n]),ref[n][0][0],'|',str(ref[n][0][1])[:150])
    s.close()
