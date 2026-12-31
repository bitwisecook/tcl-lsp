"""An object mixes a class into itself, or only the class object changes, and the called method exists through a later or hidden change.
python3 p.py V BUILD... ; every program is run; FALSE = W308 although the program runs."""
import sys,os,re,subprocess,json,collections,tempfile
V=sys.argv[1];P={};D=tempfile.mkdtemp(prefix='selfmix')
XB='oo::class create X {method f args {return xf}}\n'
SM={'ctor':'constructor {} {oo::objdefine [self] mixin X}','ctorb':'constructor {} {oo::objdefine [self] {mixin X}}','add':'constructor {} {oo::objdefine [self] mixin -append X}','two':'constructor {} {oo::objdefine [self] mixin Y X}','ns':'constructor {} {oo::objdefine [self] mixin ::X}','myself':'constructor {} {oo::objdefine [self object] mixin X}','ns2':'constructor {} {oo::objdefine [namespace which [self]] mixin X}','next':'constructor {} {next\noo::objdefine [self] mixin X}','cond':'constructor {{a 1}} {if {$a} {oo::objdefine [self] mixin X} else {oo::objdefine [self] mixin Y}}'}
XV={'latermeth':XB+'@C@oo::define X method nope args {return n}\n','latermix':XB+'@C@oo::class create M {method nope args {return n}}\noo::define X mixin M\n','super':'oo::class create M {method nope args {return n}}\noo::class create X {superclass M}\n@C@','latersuper':XB+'@C@oo::class create M {method nope args {return n}}\noo::define X superclass M\n','unk':'oo::class create X {method unknown {m args} {return u}}\n@C@','laterunk':XB+'@C@oo::define X method unknown {m args} {return u}\n','supunk':'oo::class create M {method unknown {m args} {return u}}\noo::class create X {superclass M}\n@C@',
'fwd':'oo::class create X {forward nope list}\n@C@','afterdef':'@C@oo::class create X {method nope args {return n}}\n','renamed':'oo::class create X0 {method nope args {return n}}\nrename X0 X\n@C@','redef':XB+'X destroy\noo::class create X {method nope args {return n}}\n@C@','proc':'proc mk n {oo::class create $n {method nope args {return n}}}\nmk X\n@C@','ren':'oo::class create X {method q args {return n}\nrenamemethod q nope}\n@C@','comp':XB+'@C@foreach m {nope b} {oo::define X method $m args {return n}}\n','imp':'namespace eval a {oo::class create X {method nope args {return n}}\nnamespace export X}\nnamespace import a::X\n@C@','filt':'oo::class create X {method fl args {return n}\nfilter fl}\n@C@','meta':'oo::class create MC {superclass oo::class\nconstructor args {next {*}$args\noo::define [self] method nope args {return n}}}\nMC create X {method f args {return xf}}\n@C@','own':XB+'@C@oo::define C method nope args {return n}\n','objd':XB+'@C@','ext':XB+'@C@oo::define X export nope\noo::define X method nope args {return n}\n','xctor':'oo::class create X {method f args {oo::objdefine [self] method nope args {return n}}}\n@C@'}
CA={'n':'puts [[C new] nope 1]','v':'set o [C new]\nputs [$o nope 1]','c':'C create o\nputs [o nope 1]','p':'proc r {} {set o [C new]; return [$o nope 1]}\nputs [r]','f':'set o [C new]\n$o f\nputs [$o nope 1]','s':'oo::class create E {superclass C}\nputs [[E new] nope 1]','o':'set o [C new]\noo::objdefine $o method nope args {return n}\nputs [$o nope 1]','oc':'set o [C new]\noo::objdefine $o class X\nputs [$o nope 1]'}
for s in SM:
    for x in XV:
        for c in CA:P[f'{s}.{x}.{c}']='oo::class create Y {method y {} {}}\n'+XV[x].replace('@C@','oo::class create C {'+SM[s]+'\nmethod k {} {}}\n')+CA[c]+'\n'
CO={'meth':'oo::objdefine C method f args {return cf}','mix':'oo::objdefine C mixin X','fwd':'oo::objdefine C forward f list'}
for s in CO:
    for x in ('own','comp','latersuper','late2'):
        for c in CA:P[f'co{s}.{x}.{c}']=XB+'oo::class create C {method k {} {}}\n'+CO[s]+'\n'+{'own':'oo::define C method nope args {return n}\n','comp':'foreach m {nope} {oo::define C method $m args {return n}}\n','latersuper':'oo::class create M {method nope args {return n}}\noo::define C mixin M\n','late2':'oo::objdefine C method new args {set o [next {*}$args]; oo::objdefine $o method nope args {return n}; return $o}\n'}[x]+CA[c]+'\n'
K=list(P)
for k in K:open(f'{D}/{k}.tcl','w').write(P[k])
open(D+'/d','w').write('foreach d [split [read stdin] \\n] {if {$d eq {}} continue\ninterp create i\nputs "@@[catch {i eval [list source $d]} m][string match {unknown method*} $m]"\ncatch {interp delete i}}\n')
r=subprocess.run(['/tmp/steward/bin/tclsh'+V,D+'/d'],input='\n'.join(f'{D}/{k}.tcl' for k in K),capture_output=True,text=True,timeout=200);x=re.findall(r'^@@(\d\d)$',r.stdout,re.M);assert len(x)==len(K),r.stderr[:300]
T=dict(zip(K,x));print(V,len(K),dict(collections.Counter(x)))
for b in sys.argv[2:]:
    W={}
    for i in range(0,len(K),200):
        for f in json.loads(subprocess.run(['/home/user/bin/tcl-'+b,'diag','--json','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in K[i:i+200]],capture_output=True,text=True).stdout):
            W[f['file'].split('/')[-1][:-4]]=[(d['line'],d['message'][:80]) for d in f['diagnostics'] if d['code']=='W308']
    fa=[k for k in K if T[k]=='00' and W[k]];print('==',b,'FALSE',len(fa),'right',sum(T[k]=='11' and bool(W[k]) for k in K),'missed',sum(T[k]=='11' and not W[k] for k in K),dict(collections.Counter('.'.join(k.split('.')[1:]) for k in fa).most_common(20)))
    for k in fa[:6]:print(k,W[k])
