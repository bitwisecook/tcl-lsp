"""The class object changes itself (own new/create/unknown/filter/mixin, or a harmless change), then an instance is called.
python3 p.py V BUILD...   FALSE = W308 on the line of a call that works; MISSED = none on a call that fails with "unknown method"."""
import sys,os,re,subprocess,json,shutil,collections
V=sys.argv[1];D=f'/tmp/r/ownnew/{V}';shutil.rmtree(D,ignore_errors=True);P={}
H='oo::class create D {method f args {return df}\nmethod g args {return dg}}\noo::class create X {method f args {return xf}\nmethod h args {return xh}}\n'
MN='oo::class create XN {method new args {return [D new]}}\n';MC='oo::class create XC {method create {n args} {return [D create $n]}}\n';MU='oo::class create XU {method unknown {m args} {return u}}\noo::class create XF {method fl args {return [D new]}\nfilter fl}\n'
O={'none':'','meth':'method f args {return cf}','fwd':'forward f list','mix':'mixin X','new':'method new args {return [D new]}','create':'method create {n args} {return [D create $n]}','unk':'method unknown {m args} {return u}',
'filt':'method fl args {return [D new]}\nfilter fl','mixnew':'mixin XN','mixcr':'mixin XC','mixunk':'mixin XU','mixfl':'mixin XF','newnext':'method new args {next {*}$args}','fwdnew':'forward new D new','ren':'method q args {return [D new]}\nrenamemethod q new','two':'method f args {return cf}\nmethod new args {return [D new]}','mixsub':'mixin XS','del':'method new args {return [D new]}\ndeletemethod new','cls':'class XM','mixadd':'mixin X XN'}
MS='oo::class create XS {superclass XN}\noo::class create XM {superclass oo::class\nmethod new args {return [D new]}}\n'
SE={'none':'','ctor':'constructor {} {oo::objdefine [self] mixin X}','ctord':'constructor {} {oo::objdefine [self] {mixin X}}','go':'method go {} {oo::objdefine [self] mixin X}','goD':'constructor {} {oo::objdefine [self] mixin X D}','cls':'constructor {} {oo::objdefine [self] class D}','var':'constructor {} {set x X\noo::objdefine [self] mixin $x}','arg':'constructor {{x X}} {oo::objdefine [self] mixin $x}','own':'constructor {} {oo::objdefine [self] mixin XU}','late':'constructor {} {oo::objdefine [self] mixin L}'}
C={'nf':'puts [[C new] f 1]','nn':'puts [[C new] nope]','ng':'puts [[C new] g 1]','nh':'puts [[C new] h 1]','vf':'set o [C new]\nputs [$o f 1]','cf':'C create o\nputs [o f 1]','ch':'C create o\nputs [o h 1]','vg':'set o [C new]\nputs [$o g 1]','go':'set o [C new]\ncatch {$o go}\nputs [$o h 1]','gn':'set o [C new]\ncatch {$o go}\nputs [$o nope 1]','sub':'oo::class create E {superclass C}\nputs [[E new] f 1]','pr':'proc r {} {set o [C new]; return [$o f]}\nputs [r]'}
F={'w':lambda b:'\n'.join('oo::objdefine C '+l for l in b.split('\n') if l),'b':lambda b:'oo::objdefine C {'+b+'}' if b else '','s':lambda b:'oo::define C {'+'\n'.join('self '+l for l in b.split('\n'))+'}' if b else ''}
for o in O:
    for f in F:
        for s in SE:
            for c in C:
                if s!='none' and o not in('none','meth','new','unk','mix'):continue
                P[f'{o}.{f}.{s}.{c}']=H+MN+MC+MU+MS+'oo::class create L {method f args {return l}}\noo::class create C {method k args {return k}\n'+SE[s]+'}\n'+F[f](O[o])+'\n'+C[c]+'\n'
T={}
for k in P:os.makedirs(f'{D}/{k}');open(f'{D}/{k}/m.tcl','w').write(P[k])
open(D+'/d.tcl','w').write('foreach d [split [read stdin] \\n] {if {$d eq {}} continue\ninterp create i\nset c [catch {i eval [list source $d/m.tcl]} m]\nputs "@@$c[string match {unknown method*} $m]"\ncatch {interp delete i}}\n')
K=list(P);r=subprocess.run(['/tmp/steward/bin/tclsh'+V,D+'/d.tcl'],input='\n'.join(f'{D}/{k}' for k in K),capture_output=True,text=True,timeout=300);x=re.findall(r'^@@(\d\d)$',r.stdout,re.M);assert len(x)==len(K),(len(x),len(K),r.stderr[:300])
T=dict(zip(K,x));print(V,len(K),'programs',dict(collections.Counter(x)))
for b in sys.argv[2:]:
    W={}
    for i in range(0,len(K),200):
        for f in json.loads(subprocess.run(['/home/user/bin/tcl-'+b,'diag','--json','--dialect','tcl'+V]+[f'{D}/{k}/m.tcl' for k in K[i:i+200]],capture_output=True,text=True).stdout):W[f['file'].split('/')[-2]]=[(d['line'],d['message'][:70]) for d in f['diagnostics'] if d['code']=='W308']
    fa=[k for k in K if T[k]=='00' and W.get(k)];mi=[k for k in K if T[k]=='11' and not W.get(k)];ri=[k for k in K if T[k]=='11' and W.get(k)]
    print(f'== {b} FALSE {len(fa)} right {len(ri)} MISSED {len(mi)}')
    for n,l in(('false',fa),('missed',mi)):print('  ',n,dict(collections.Counter('.'.join((k.split('.')[0],k.split('.')[2])) for k in l).most_common(40)))
    if os.environ.get('SHOW'):[print('FALSE',k,W[k]) for k in fa]
