# p.py V new old...: programs that hand a variable NAME to a Tcllib command (or to a procedure from another file), minified at every level and optimised, against the original under tclsh
import sys,subprocess,os,itertools
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];R=os.path.expanduser('~/src/tcl-lsp-steward');M=R+'/tcllib-src/modules';os.makedirs('t',exist_ok=True)
open('t/lib.tcl','w').write('proc setit {n v} {upvar 1 $n q; set q $v}\nproc bump {n} {upvar 1 $n q; incr q}\nproc each {n l b} {upvar 1 $n q; foreach q $l {uplevel 1 $b}}\n')
C={
'getopt':('cmdline','set arguments {-verbose -name bob rest}\nset chosen {}\nwhile {[set status [cmdline::getopt arguments {verbose name.arg} option value]] == 1} {lappend chosen $option $value}\nputs $chosen,$arguments'),
'getopt2':('cmdline','set arguments {-verbose x}\nset status [::cmdline::getopt arguments {verbose} option value]\nputs $status,$option,$value,$arguments'),
'getoptions':('cmdline','set arguments {-verbose rest more}\narray set params [cmdline::getoptions arguments {{verbose "be loud"} {name.arg none "a name"}}]\nputs $params(verbose),$params(name),$arguments'),
'typed':('cmdline','set arguments {-count 4 rest}\narray set params [cmdline::typedGetoptions arguments {{count.integer 0 "n"}}]\nputs $params(count),$arguments'),
'known':('cmdline','set arguments {-verbose x}\nset status [cmdline::getKnownOpt arguments {verbose} option value]\nputs $status,$option,$value'),
'setadd':('struct::set','set colours {red blue}\nstruct::set add colours {green}\nstruct::set include colours black\nstruct::set exclude colours red\nputs [lsort $colours]'),
'setsub':('struct::set','set colours {red blue}\nstruct::set subtract colours {red}\nputs $colours'),
'lassign':('struct::list','set numbers {1 2 3}\nstruct::list assign $numbers first second third\nputs $first,$second,$third'),
'lshift':('struct::list','set numbers {1 2 3}\nset first [struct::list shift numbers]\nputs $first,$numbers'),
'lswap':('struct::list','set numbers {1 2 3}\nputs [struct::list swap $numbers 0 2]'),
'filterfor':('struct::list','set numbers {1 2 3 4}\nputs [struct::list filterfor element $numbers {$element > 2}]'),
'mapfor':('struct::list','set numbers {1 2 3 4}\nputs [struct::list mapfor element $numbers {expr {$element * 2}}]'),
'foreachperm':('struct::list','set numbers {1 2 3}\nset count 0\nstruct::list foreachperm order $numbers {incr count; lappend all $order}\nputs $count,$all'),
'do':('control','set counter 0\ncontrol::do {incr counter} while {$counter < 4}\nputs $counter'),
'asn':('asn','set payload [asn::asnInteger 5]\nasn::asnGetInteger payload number\nputs $number'),
'asnseq':('asn','set payload [asn::asnSequence [asn::asnInteger 5]]\nasn::asnGetSequence payload inner\nasn::asnGetInteger inner number\nputs $number'),
'interp':('interp','set number 3\nputs $number'),
'ext':(None,'setit total 4\nbump total\nputs $total'),
'extloop':(None,'set numbers {1 2 3}\nset total 0\neach element $numbers {incr total $element}\nputs $total,$element'),
}
W={'top':'%s','proc':'proc run {argument} {\n%s\n}\nrun 1','method':'oo::class create Runner {\nmethod run {argument} {\n%s\n}\n}\n[Runner new] run 1','ns':'namespace eval work {\nproc run {argument} {\n%s\n}\n}\nwork::run 1','lambda':'apply {{argument} {\n%s\n}} 1','imp':None}
if float(V)<8.6:W.pop('method')
P={}
for c,(p,t) in C.items():
    for w,f in W.items():
        if w=='imp':
            if p in('cmdline','struct::set'):
                P[f'{c}.imp']=f'lappend auto_path {M}\npackage require {p}\nnamespace import ::{p.split("::")[0]}::*\nproc run {{argument}} {{\n{t.replace("::cmdline::","").replace("cmdline::","").replace("struct::set","set::") if p=="cmdline" else t.replace("struct::set","::struct::set")}\n}}\nrun 1\n'
            continue
        P[f'{c}.{w}']=(f'lappend auto_path {M}\npackage require {p}\n' if p else f'source {os.getcwd()}/t/lib.tcl\n')+f%t+'\n'
def tc(f):
    r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=30,stdin=subprocess.DEVNULL);return r.returncode,r.stdout,r.stderr.split('\n')[0]
MODES={'opt':['opt'],'full':['opt','--profile','full'],'min':['minify'],'compact':['minify','--compact'],'aggr':['minify','--aggressive'],'iso':['minify','--aggressive','--isolated']}
def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);o=tc(f);out={}
    if o[0]:return k,o,None
    for b in B:
        for m,a in MODES.items():
            r=subprocess.run([R+'/bin/tcl-'+b]+a+['--dialect','tcl'+V,f],capture_output=True,text=True);g=f't/{V}.{k}.{b}.{m}.tcl';open(g,'w').write(r.stdout);x=tc(g) if r.stdout else (9,'','no output '+r.stderr[:80])
            if x[:2]!=o[:2]:out[b,m]=x[2][:70]
    return k,o,out
with ThreadPoolExecutor(8) as e:X=list(e.map(one,P))
print(V,len(X),'skipped (original fails)',[(k,o[2][:60]) for k,o,r in X if r is None])
for b in B:
    for m in MODES:
        l=[(k,r[b,m]) for k,o,r in X if r and (b,m) in r];print(b,m,'wrong',len(l),l[:30])
