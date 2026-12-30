# p.py V new old...: scripts, templates and expressions that a command runs without showing it (#3344), and globals that a procedure reads or writes
# through the text of its arguments (#3406). `opt` and `opt --profile full` output must print what the original prints. SEED, N, SHARE=i/n.
import sys,os,re,random,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True);R=random.Random(int(os.environ.get('SEED','1')));c=R.choice
new=v>=8.5;n86=v>=8.6
# @ is the script, n the variable (spelled N), h a fresh name
def wr(N):return c([f'incr {N}',f'incr {N} 2',f'set {N} 7',f'append {N} 5',f'lappend {N} x',f'unset {N}',f'set k ${N}',f'set k ${N}; set {N} 8',f'set {N} [expr {{${N} + 1}}]',f'foreach {N} {{3 4}} {{}}',f'if {{${N} > 3}} {{incr {N}}}',f'scan 6 %d {N}',f'regexp {{.}} q {N}',f'catch {{error boo}} {N}',f'incr m; set {N} $m']+([f'lassign {{5 6}} {N}',f'dict set {N} a 1' ,f'incr {{*}}{{{N} 3}}'] if new else [])+([f'try {{set {N} 2}} finally {{}}'] if n86 else []))
RUN=['eval {@}','eval [list eval {@}]','catch {@}','catch {@} e','if 1 {@}','if {$m} {@} else {set z 1}','if 0 {} elseif 1 {@}','if 1 then {@}','foreach x {1 2} {@}','for {set i 0} {$i < 2} {incr i} {@}','for {set i 0} {$i < 2} {incr i; @} {}','for {@} {0} {} {}','while 1 {@; break}',
 'switch a {a {@}}','switch a a {@}','switch -exact -- a {b {} a {@}}','switch -glob $w {a* - b {@} default {@}}','switch $w "a {@}"','switch $w [list a {@}]','switch $w $cl','uplevel 0 {@}','uplevel 0 [list eval {@}]','subst {[@]}','subst $o {[@]}','subst $o {x[@]y}','subst {a[@]b[}','subst -novariables {$zz[@]}','subst -nocommands {[@]}','subst "\\[@\\]"','subst $tp','subst $o $tp','time {@}','time {@} 2',
 'expr {[@; set z 3] + 1}','expr "\\[@; set z 3\\] + 1"','expr 1+\\[@\\;set\\ z\\ 3\\]','expr $ex','if $ex {set z 1}','while $wx {break}','set cb {@}; eval $cb','eval $s','eval $s ; set z 1','catch $s','if 1 $s','if $s2','foreach x 1 $s','$ev {@}','$ev $s','run {@}','run $s','run0 {@}','sb','ali {@}','eval "@"','eval { @ } ;','string length [@]','list a [list b [@]]','lsort -command cmp {2 1}','set z a[@]b','puts -nonewline [@]','namespace eval [namespace current] {}','return -code ok [@]','if {[@; set z 1] && 1} {set z 2}','if {0 && [@]} {}','if {$m || [@; set z 1]} {}','expr {$m ? 1 : [@; set z 0]}','after 0 [list set ::aft 1]; vwait ::aft; @']
if new:RUN+=['if {*}{1 {@}}','if 1 {*}{{@}}','if {*}{0 {} else {@}}','if {*}{$m {@}}','if {*}[list 1 {@}]','foreach {*}{x {1 2} {@}}','foreach {*}{x 1} {@}','foreach x {*}{{1 2} {@}}','while {*}{1 {@; break}}','for {*}{{set i 0} {$i < 2}} {incr i} {@}','for {set i 0} {*}{{$i < 2} {incr i} {@}}','switch {*}{a {a {@}}}','switch {*}{-- a} {a {@}}','switch a {*}{b {} a {@}}','switch {*}{$w {default {@}}}','catch {*}{{@}}','catch {*}{{@} e}','eval {*}{{@}}','{*}{eval {@}}','{*}$pfx {@}','{*}$l','{*}[list eval {@}]','uplevel {*}{0 {@}}','subst {*}{-nobackslashes {[@]}}','subst {*}{{[@]}}','time {*}{{@}}','if {*}$il','foreach {*}$fl','switch {*}$sl','expr {*}{{[@; set z 3]}}','dict for {k v} {a 1} {@}','dict for {*}{{k v} {a 1} {@}}','dict with dd {@}','dict update dd a u {@}','apply [list {} {uplevel 1 {@}}]','apply {s {uplevel 1 $s}} {@}','if {*}{} 1 {@}','run {*}{{@}}','dict with dd {*}{{@}}','dict filter {a 1 b 2} script {k v} {@; set z 1}']
if n86:RUN+=['try {@}','try {*}{{@}}','try {error x} on error {e o} {@}','try {error x} on error {*}{{e o} {@}}','try {*}{{error x} on error e {@}}','try {} finally {@}','try {*}{{} finally {@}}','try {error x} trap {} {} {@}','try $s on error {} {set z 1}','lmap x {1 2} {@}','lmap {*}{x {1 2} {@}}','coroutine co eval {@}','tailcall_','dict map {k v} {a 1} {@}']
if v>=9:RUN+=['regsub -all -command {a} aa {apply {x {uplevel 1 {@}}}}','lseq 2; @','timerate {@} 1 1']
RUN=[x for x in RUN if x!='tailcall_' and x.count('"@')==0]
use=lambda N:c([f'puts ${N}',f'puts [expr {{${N} + 1}}]',f'if {{${N} == 41}} {{puts same}} else {{puts other${N}}}',f'puts <${N}$m>',f'puts [list ${N} [info exists k]]',f'switch -- ${N} 41 {{puts is41}} default {{puts not41}}',f'set y ${N}; puts $y',f'puts [string length ${N}]',f'while {{${N} < 44}} {{incr {N}; puts -nonewline .}}; puts ${N}'])
g=lambda s:'catch {%s} m; puts $m'%s
def hidden():
    N='n';w=wr(N);r=c(RUN)
    if ';' in w and any(x in r for x in('set z a[@]',)):w='incr n'
    L=[f'set n {c([41,41,41,3,"{}","abc","{4 1}"])}',f'set m {c([1,1,2])}','set w a','set o -nobackslashes','set ev eval','set z 0','set dd {a 1}']
    P={'$cl':'set cl {a {%s}}','$tp':'set tp {[%s]}','$ex':'set ex {[%s; set z 3] > 0}','$wx':'set wx {[%s; set z 0]}','$s2':'set s2 "1"','$s':'set s {%s}','$pfx':'set pfx {eval}','$l':'set l {eval {%s}}','$il':'set il {1 {%s}}','$fl':'set fl {x {1 2} {%s}}','$sl':'set sl {a {a {%s}}}'}
    for k,t in P.items():
        if re.search(re.escape(k)+r'(?!\w)',r):L.append(t.replace('%s',w))
    x=r.replace('@',w);q=R.random()
    if q<.35:x=f'set r [{x}]'
    elif q<.5:x=f'puts [{x}]'
    elif q<.6:x=f'set r "a[{x}]b"'
    elif q<.68:x=f'if {{[string length [{x}]] >= 0}} {{set z 5}}'
    elif q<.74:x=f'set r [list [{x}] [set n]]'
    if R.random()<.3:x=f'catch {{{x}}}'
    if R.random()<.12:x=f'if {{$m == 1}} {{{x}}}'
    if R.random()<.1:x=f'foreach j {{1 2}} {{{x}}}'
    T=[x,use(N)]
    if R.random()<.3:T.insert(1,f'set n {c([9,41])}')
    if R.random()<.5:T+=[c(['set n 9','incr n','set m 3']),use(N)]
    b='\n    '.join(L+T);H=f'proc run s {{uplevel 1 $s}}\nproc run0 s {{upvar 1 n n; upvar 1 m m; eval $s}}\ninterp alias {{}} sb {{}} subst {{[{w}]}}\ninterp alias {{}} ali {{}} uplevel 0\nproc cmp {{a b}} {{uplevel 1 {{{w}}}; return 0}}\n'
    used=[l for l in H.splitlines() if re.search(r'(?<!\w)%s(?!\w)'%re.match(r'proc (\w+)|interp alias \{\} (\w+)',l).group(0).split()[-1],b)]
    H=''.join(l+'\n' for l in used);p=R.random()
    if p<.55:return H+f'proc p {{}} {{\n    {b}\n}}\n'+g('p')+'\n'
    if p<.7:return H+b.replace('\n    ','\n')+'\n'
    if p<.8:return H+f'proc p {{}} {{\n    global n m\n    {b}\n}}\n'+g('p')+'\nputs [info exists n]\n'
    if p<.9:return H+f'namespace eval ns {{\n    variable n 1 m 1\n    proc p {{}} {{\n    variable n\n    {b}\n    }}\n}}\n'+g('ns::p')+'\nputs [info exists ns::n]\n'
    if n86:return H+f'oo::class create K {{\n    variable n\n    method p {{}} {{\n    {b}\n    }}\n}}\nset ob [K new]\n'+g('$ob p')+'\n'
    return H+f'proc p {{n}} {{\n    {b}\n}}\n'+g('p 41')+'\n'
# %c: how the procedure uses its argument; kind e = expression text, s = script text, v = variable name, t = template
Q=[('e','if $c {return 1}; return 0'),('e','return [expr $c]'),('e','expr $c'),('e','while $c {return 1}; return 0'),('e','for {} $c {} {return 1}; return 0'),('e','return [expr ($c)+1]'),('e','return [expr "$c"]'),('e','if 1&&($c) {return 1}; return 0'),('e','set d $c; if $d {return 1}; return 0'),('e','if {0} {} elseif $c {return 1}; return 0'),('e','return [q2 $c]'),('e','return [uplevel 1 [list expr $c]]'),('e','return [uplevel #0 expr [list $c]]'),('e','return [namespace eval :: [list expr $c]]'),
 ('s','eval $c'),('s','uplevel 1 $c'),('s','uplevel #0 $c'),('s','catch $c r; return $r'),('s','if 1 $c'),('s','namespace eval :: $c'),('s','foreach x 1 $c; return ok'),('s','switch a a $c'),('s','switch a [list a $c]'),('s','time $c; return ok'),('s','interp eval {} $c'),('s','after 0 $c; after 1 {set ::aft 1}; vwait ::aft; return ok'),('s','return [eval $c]x'),('s','set d "$c"; eval $d'),('s','q3 $c'),('s','proc tmp {} $c; tmp'),('s','subst "\\[$c\\]"'),('s','lappend ::hooks $c; foreach h $::hooks {eval $h}; return ok'),('s','trace variable ::tv w "$c;#"; set ::tv 1; return ok' if v<8.7 else 'trace add variable ::tv write "$c;#"; set ::tv 1; return ok'),('s','for {} {1} $c {break}; return ok'),('s','set ::cb $c; eval $::cb'),
 ('v','return [set ::$c]'),('v','upvar #0 $c x; return $x'),('v','upvar 1 $c x; return $x'),('v','upvar 1 $c x; incr x; return $x'),('v','global $c; return [set $c]'),('v','info exists ::$c'),('v','uplevel #0 set $c'),('v','uplevel 1 [list incr $c]'),('v','return [expr \\$::$c+1]'),('v','unset ::$c; return ok'),('v','catch {upvar 1 $c x; unset x}; return ok'),('v','subst \\$::$c'),('v','upvar 1 $c x; foreach x {5 6} {}; return $x'),
 ('t','subst $c'),('t','return [subst -nocommands $c]'),('t','return <[subst $c]>'),('t','q4 $c')]
if new:Q+=[('s','{*}$c'),('s','apply [list {} $c]'),('s','apply [list {} $c ::]'),('e','apply {c {expr $c}} $c'),('e','if {*}[list $c {return 1}]; return 0'),('s','dict for {k v} {a 1} $c; return ok'),('s','if {*}[list 1 $c]')]
if n86:Q+=[('s','try $c'),('s','try {} finally $c; return ok'),('s','lmap x 1 $c'),('s','coroutine co eval $c'),('s','tailcall eval $c'),('s','tailcall uplevel 1 $c')]
def ge(N):return c([f'${N} > 2',f'${N}==3',f'[set {N}] > 2',f'[incr {N}] > 3',f'1 && ${N}',f'${N} ? 4 : 5',f'[info exists {N}]'])
def gs(N):return c([f'expr {{${N} > 2}}',f'set {N}',f'set {N} 5',f'incr {N}',f'puts ${N}',f'string length ${N}',f'unset {N}',f'append {N} 1',f'if {{${N} == 3}} {{puts three}}',f'puts [list ${N}]'])
def gt(N):return c([f'${N}',f'a${{{N}}}b',f'[set {N}]',f'\\${N}',f'[incr {N}]',f'${N}$other' if N=='lim' else f'${N}'])
def glob():
    k,b=c(Q);N=c(['::lim','::lim','lim']);A={'e':ge,'s':gs,'t':gt}.get(k,lambda N:'lim')(N);D=R.random()
    H='proc q2 c {if $c {return 1}; return 0}\nproc q3 c {uplevel #0 $c}\nproc q4 c {uplevel #0 [list subst $c]}\n';H=''.join(l+'\n' for l in H.splitlines() if l.split()[1] in b)
    nq=c(['q','q','q','ns::q']);H+='namespace eval ns {}\n' if nq!='q' else ''
    if D<.75:H+=f'proc {nq} {{c}} {{{b}}}\n';call=f'{nq} {{{A}}}'
    elif D<.85:H+=f'proc {nq} {{{{c {{{A}}}}}}} {{{b}}}\n';call=nq
    elif D<.93:H+=f'proc {nq} {{x args}} {{set c [lindex $args 0]; {b}}}\n';call=f'{nq} 1 {{{A}}}'
    else:H+=f'proc {nq} {{c}} {{{b}}}\ninterp alias {{}} aq {{}} {nq} {{{A}}}\n';call='aq'
    r=R.random();T=[]
    if r<.12:T.append(f'set cc {{{A}}}');call=call.replace(f'{{{A}}}','$cc')
    r=R.random();call={0:f'puts [{call}]',1:f'set r [{call}]; puts $r',2:call,3:f'catch {{{call}}} r; puts $r',4:f'if {{[{call}] eq "1"}} {{puts one}}',5:f'puts "a[{call}]"'}[int(r*6)] if new else f'puts [{call}]'
    S='set lim %s'%c([3,3,3,1,0]);I=[S]
    if R.random()<.3:I=[S,f'set lim {c([2,3,8])}']
    if R.random()<.2:I+=['if {$lim > 1} {set lim 3}']
    T+=I+[call]
    if R.random()<.3:T+=['puts [info exists lim]']
    if R.random()<.6:T+=['set lim 9']
    T+=[c(['puts $lim','puts [expr {$lim + 1}]','if {$lim == 3} {puts still}','puts done'])]
    if R.random()<.3:T+=['set lim 4',call,'puts [info exists lim]']
    if R.random()<.2:return H+'proc main {} {\n    global lim\n    '+'\n    '.join(T)+'\n}\n'+g('main')+'\n'
    if R.random()<.15:return H+'namespace eval ot {\n    '+'\n    '.join(T)+'\n}\n'
    return H+'\n'.join(T)+'\n'
P={}
for i in range(int(os.environ.get('N','1000'))):P[('h' if i%5<3 else 'g')+f'{i:05}']=(hidden if i%5<3 else glob)()
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));K=sorted(P)[i-1::n]
for k in K:open(f't/{V}.{k}.tcl','w').write(f'# @@{k}@@\n'+P[k])
def run(f):
    try:r=subprocess.run(['tclsh'+V,f],capture_output=True,timeout=10,stdin=subprocess.DEVNULL);e=r.stderr.split(b'\n')[0];return r.returncode,re.sub(rb'[\d.]+ microseconds',b'N microseconds',r.stdout),e
    except subprocess.TimeoutExpired:return 'T',b'',b''
def opt(a):
    b,h,L=a;r=subprocess.run(['../../bin/tcl-'+b,*h.split(),'--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True);o={}
    for x in re.split(r'(?m)^(?=# @@)',r.stdout):
        m=re.match(r'# @@(.*?)@@',x)
        if m:o[m[1]]=re.split(r'(?m)^# ---',x)[0]
    assert set(o)==set(L),(b,len(o),len(L),r.stderr[:300]);return b,h,o
D={}
def chk(a):
    b,h,k,t=a;g=f't/{V}.{k}.{b}.{h.replace(" ","")}.out';open(g,'w').write(t);ch=t.strip()!=(f'# @@{k}@@\n'+P[k]).strip()
    return b,h,k,(run(g)==W[k]) if ch else True,ch
with ThreadPoolExecutor(5) as e:
    W=dict(zip(K,e.map(run,[f't/{V}.{k}.tcl' for k in K])));K=[k for k in K if W[k][0]!='T'];H=('opt','opt --profile full')
    J=[(b,h,k,t) for b,h,o in e.map(opt,[(b,h,K[j:j+50]) for b in B for h in H for j in range(0,len(K),50)]) for k,t in o.items()];X=list(e.map(chk,J))
bad=collections.defaultdict(set)
for b,h,k,ok,_ in X:
    if not ok:bad[b,h].add(k)
print(V,'seed',os.environ.get('SEED','1'),len(K),'programs, tclsh errors',sum(w[0]!=0 for w in W.values()),'timeouts',sum(w[0]=='T' for w in W.values()))
for b in B:
    for h in H:print(b,h,'changed',sum(ch for x,y,_,_,ch in X if (x,y)==(b,h)),'wrong',len(bad[b,h]),sorted(bad[b,h])[:12])
for o in B[1:]:
    for h in H:
        l=sorted(bad[B[0],h]-bad[o,h]);print('vs',o,h,'WORSE',len(l),l[:30],'better',len(bad[o,h]-bad[B[0],h]))
