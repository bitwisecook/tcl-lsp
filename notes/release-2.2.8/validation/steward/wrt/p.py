# p.py I/N engine...: both runtimes against tclsh. engine: vm-SUFFIX (tclvm) or rs-SUFFIX (standalone run_script). V = release
import subprocess,sys,os,itertools
from concurrent.futures import ThreadPoolExecutor
V=os.environ.get('V','8.6');v=float(V);B='/Users/jimd/src/tcl-lsp-steward/bin/';X={}
val=['{}','a','abc','{a b c}','{a {b c}}','0','1','-1','010','0x1F','1.5','1e3',' {  7 }','"a\\x00b"','\\u00e9t\\u00e9','{a b','end','end-1','-nocase','--','99999999999999999999','{a 1 b 2}','{a 1 b}','"\\{"','*','?','[a-c]','%d','true','Inf']
val=[x for x in val if x!='{a b']
C1='string length|string tolower|string toupper|string totitle|string trim|string trimleft|string trimright|string reverse|string bytelength|string is integer|string is double -strict|string is list|string is boolean|string is alpha|string is wideinteger|string is entier|string is ascii|string is|string|string foo|llength|lreverse|concat|list|join|split|lsort|lsort -integer|lsort -dictionary|lsort -real|lsort -unique|lsort -decreasing|expr|format|format %s|format %d|format %x|format %5.2f|format %c|format %e|format %-5s|format %05d|format %ld|format %b|format %u|format %i|format %o|format %#x|format %#o|format %s%s|scan|scan 12|scan {12 ab} |binary format a3|binary format H4|binary format c|binary format s|binary format i|binary scan abc|info exists|info commands|info args|info body|info default|info level|info complete|info vars|info script|info foo|info|array size|array names|array get|array exists|array foo|array|namespace exists|namespace qualifiers|namespace tail|namespace children|namespace parent|namespace current|namespace foo|namespace|incr x|append s|lappend s|unset|catch|eval|error|return|uplevel|subst|regexp a|regexp {^a.*c$}|regexp -inline {[a-z]+}|regexp -all {[a-z]}|regexp -nocase A|regsub -all a|encoding convertto utf-8|encoding convertfrom utf-8|encoding foo|clock format 0 -gmt 1 -format|clock scan|clock foo|file tail|file dirname|file extension|file rootname|file join a|file split|file exists|file foo|dict size|dict keys|dict values|dict get|dict create|dict foo|dict|package require|package vcompare 1.2|package vsatisfies 1.2|package provide zz|package present|package foo|interp exists|interp foo|interp alias {} q|after cancel|after info|after foo|chan foo|trace info variable|trace foo|trace add variable|switch|switch a|foreach|foreach x|while|for|if|if 1|proc|proc f|rename|rename f|apply|lassign|lrepeat 2|lrepeat|lindex {a b c}|lindex|lindex {{a b} c} 0|lrange {a b c} 0|lrange {a b c}|linsert {a b c} 1|linsert {a b c}|lreplace {a b c} 0|lreplace {a b c}|lsearch {a b c}|lsearch -glob {a b c}|lsearch -all {a b a}|lsearch -integer {1 2}|lsearch -regexp {ab b}|lset l 0|string index abc|string index|string range abc 0|string range abc|string repeat ab|string first b|string last b|string match a*|string match|string compare abc|string equal abc|string map {a 1 b 2}|string map|string replace abc 0|string replace abc 0 1|string cat a|string wordend {ab cd}|string wordstart {ab cd}|string insert abc 1|global|variable|upvar 1|time|tcl_foo|::tcl::mathfunc::abs|::tcl::mathop::+|::tcl::mathop::+ 1|::tcl::mathop::==|throw|throw A|tailcall|coroutine|yield|try|lmap|lmap x|ledit|lseq|lseq 3|lpop'.split('|')
for i,c in enumerate(C1):
    for j,a in enumerate([None]+val):X[f'C.{i}.{j}']='set s S; set x 5; set l {a b c}\nproc f {a {b 2}} {return $a}\nputs [catch {'+c+(' '+a if a is not None else '')+'} m]:$m\nputs $::errorInfo\ncatch {puts $::errorCode}\n'
OPS=['+','-','*','/','%','<<','>>','<','==','eq','&','|','^','&&','||']+(['**','in','ne'] if v>=8.5 else [])+(['lt'] if v>=9 else [])
AT=['0','1','-7','3','010','0x1F','1.5','1e400','abc','{}','2147483647','9223372036854775807','-9223372036854775808','18446744073709551616','1e20','-0.0','" 5 "','true','1_000','0d10','.5','5.','NaN']
for i,o in enumerate(OPS):
    for a in AT:
        X[f'E.{i}.{AT.index(a)}']='proc e {a b} {expr {$a '+o+' $b}}\nforeach b {'+' '.join(x if x[0]!='"' else '{ 5 }' for x in AT)+'} {puts [catch {e '+a.replace('"',"\"")+' $b} m]:$m}\n'
FN='abs acos asin atan ceil cos cosh double exp floor int log log10 round sin sqrt tan wide bool entier isqrt max min isnan isinf fmod hypot pow atan2 srand rand foo'.split()
for f_ in FN:X[f'F.{f_}']='foreach a {'+' '.join(x if x[0]!='"' else '{ 5 }' for x in AT)+'} {puts [catch {expr {'+f_+'($a)}} m]:$m; puts [catch {expr {'+f_+'($a,2)}} m]:$m}\n'.replace('puts [catch {expr {rand($a)}} m]:$m','')
CTX={'top':'%s','proc':'proc p {} {%s}\np','cat':'puts [catch {%s} m o]:$m','ev':'eval {%s}','ns':'namespace eval n {%s}','ul':'proc p {} {uplevel 1 {%s}}\np','if':'if {1} {%s}','fe':'foreach q {1 2} {%s}','sw':'switch a {a {%s}}','ali':'proc p {} {%s}\ninterp alias {} al {} p\nal','ren':'proc p {} {%s}\nrename p pp\npp','ch':'interp create i\ni eval {%s}','tr':'proc cb args {%s}\nset z 1\ntrace add variable z write cb\nset z 2','te':'proc cb args {%s}\nproc g {} {return 1}\ntrace add execution g enter cb\ng','bg':'after 0 {%s}\nupdate\nafter 1 {set d 1}\nvwait d'}
if v>=8.5:CTX.update({'ap':'apply {{} {%s}}','du':'set d {a 1}\ndict with d {%s}'})
if v>=8.6:CTX.update({'try':'try {%s} on error {m o} {puts $m[dict get $o -errorinfo]}','trf':'try {%s} finally {puts F}','m':'oo::class create C {method m {} {%s}}\n[C new] m','co':'proc g {} {yield 1; %s}\ncoroutine c g\nc','tc':'proc p {} {%s}\nproc q {} {tailcall p}\nq','lm':'lmap q {1 2} {%s}','cn':'oo::class create C {constructor {} {%s}}\nC new'})
BD={'err':'error boom','err3':'error boom info code','un':'nosuch 1 2','ar':'string length','ex':'expr {1/0}','exv':'set a x; expr {$a + 1}','nv':'puts $nope','brk':'break','ret':'return -code error rr','reti':'return -code error -errorinfo ii -errorcode cc rr','r2':'return -code 2 x','deep':'set y 1\n    set y [string length [nosuch]]','cmdl':'nosuch {a\nb} [list 1 2]','long':'nosuch '+'abcdefghij '*20,'inc':'incr nope(1) x','c5':'return -code 5 five'}
for c,a in CTX.items():
    for b,x in BD.items():X[f'T.{c}.{b}']=a.replace('%s',x)+'\n';X[f'U.{c}.{b}']='catch {'+a.replace('%s',x)+'} m\nputs $m\nputs $errorInfo\nputs $errorCode\n'
ALI={'ren':'rename %b zz','ali':'interp alias {} zz {} %b','al1':'interp alias {} zz {} %b %1','q':'','ns':'namespace eval k {namespace export *}; interp alias {} ::k::zz {} %b','ch':'interp create i; interp alias i zz {} %b'}
for a,t in ALI.items():
    for j,(b,o) in enumerate([('string','length'),('llength','a'),('lindex','a'),('set','a'),('incr','a'),('array','get'),('info','args'),('proc','a'),('foreach','a'),('regexp','a'),('namespace','eval'),('interp','eval'),('format',''),('lsort','-index'),('if',''),('while','1'),('dict','get'),('expr','')]):
        if b=='dict' and v<8.5:continue
        n={'q':'::'+b,'ns':'::k::zz','ch':'i eval zz'}.get(a,'zz');X[f'A.{a}.{j}']=t.replace('%b',b).replace('%1',o)+f'\nputs [catch {{{n}}} m]:$m\nputs [catch {{{n} {o}}} m]:$m\nputs [catch {{{n} {o} 1 2 3 4}} m]:$m\n'
def tc(c):
    try:r=subprocess.run(c,capture_output=True,timeout=12,stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:return 99,'timeout',''
    d=lambda x:x.decode('utf-8','replace');return r.returncode,d(r.stdout),d(r.stderr)
def f(a):
    k,s,b=a;p=f't/{V}-{k}.tcl';open(p,'w',encoding='utf-8').write(('catch {set errorInfo {}}; catch {set errorCode {}}\n' if V=='8.4' else '')+s);w=tc(['/opt/homebrew/bin/tclsh9.1' if V=='9.1' else '/usr/local/bin/tclsh'+V,p])
    if w[0]==99:return k,'skip',w,{}
    R={}
    for e in b:
        x,y=e.split('-',1);g=tc([B+('tclvm-' if x=='vm' else 'run_script-')+y,'--tcl-version',V]+(['--quiet'] if x=='rs' else [])+[p]);R[e]=((g[:3]==w[:3]) if x=='vm' else g[1]==w[1],g)
    return k,'',w,R
if __name__=='__main__':
    i,n=map(int,sys.argv[1].split('/'));b=sys.argv[2:];I=[(k,s,b) for j,(k,s) in enumerate(X.items()) if j%n==i]
    with ThreadPoolExecutor(6) as e:L=list(e.map(f,I))
    print(V,len(X),len(I),'skip',sum(r[1]=='skip' for r in L))
    for e in b:
        bad=[r for r in L if r[3] and not r[3][e][0]];fam={}
        for r in bad:
            x=r[0].split('.');x=x[0]+'.'+(C1[int(x[1])] if x[0]=='C' else x[1]);fam[x]=fam.get(x,0)+1
        print(' ',e,'wrong',len(bad),sorted(fam.items(),key=lambda z:-z[1])[:30]);open(f'out-{V}-{e}-{i}of{n}','w').write('\n'.join(repr((r[0],r[2],r[3][e][1])) for r in bad))
    if len(b)>1:
        w=[r[0] for r in L if r[3] and not r[3][b[0]][0] and r[3][b[-1]][0]];print('  worse than',b[-1],len(w),w[:40])
