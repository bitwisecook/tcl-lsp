import subprocess,sys,os,itertools
S='/tmp/claude-0/s/942047436202/scratchpad/'
B={'before':S+'pr3167/tcl','after':S+'ei/tclS'}
V=r'''$k
${k}
"$k"
"x$k"
x$k
$k$k
"{$k}"
"a{$k}b"
"{ $k }"
"{a b} $k"
"\{$k\}"
"\{$k"
"$k\}"
"\} $k"
"\{[g [expr {$k}]]"
"$c(\})$k"
"\$k"
\$k
"\\$k"
\\$k
"\[$k\]"
"{\$k}"
"{\\$k}"
"\"$k\""
"$k\n"
{$k}
{$a($k)}
$a($k)
${a(1)}
"$a($k)"
v$a($k)
"v$a($k)w"
"{$a($k)}"
"{{$a($k)}}"
"{a} {$k}"
$a($b($k))
$a($b($c($k)))
$a(${k})
$c(x$k)
$c(x${k}y)
$c($k,$k)
$c({$k})
$c("$k")
"$c({$k})"
$c(\$k)
$c(\\$k)
"$c($k x)"
$a([string length $k])
$a([expr {$k}])
$a([expr $k])
"$a([expr {$k}])"
"{$a([expr {$k}])}"
$a($b([expr {$k}]))
$a([g $b($k)])
$a([g [expr {$k}]])
$::a($k)
$::a($::b($k))
${::a(1)}$k
$::n::d($k)
"$::n::d($k)"
$::n::d($::b($k))
[set ::a($k)]
[set a($k)]
[set k]
"{[set k]}"
[g [set k]]
[g $k]
[g "$k"]
[g {$k}]
[g "{$k}"]
[g "{$a($k)}"]
[g $a($k)]
[g $a($b($k))]
[g $a([expr {$k}])]
[g "$a([expr {$k}])"]
[g "[expr {$k}]"]
[g x[expr {$k}]]
[g "{[expr {$k}]}"]
"{[g $k]}"
"{[expr {$k}]}"
"{[g [expr {$k}]]}"
[expr {$k}]
[expr $k]
[expr "$k"]
[expr {"$k"}]
[expr {"{$k}"}]
[expr {"$a($k)"}]
[expr {$a($k)}]
[expr {"$a([expr {$k}])"}]
[expr {$a([expr {$k}])}]
[expr {$c({$k})}]
[expr {[g $k]}]
[expr {[g [expr {$k}]]}]
[expr {[g $a($k)] eq "z"}]
[expr $k + 1]
[expr $k+$b($k)]
[expr {$k} + 1]
[expr {$k > 2 ? "a" : "b"}]
[expr {1 ? $k : 0}]
[expr {0 ? 0 : $a($k)}]
[expr {$k==1 ? $a($k) : "z"}]
[expr {1 && $k}]
[expr {0 || $k}]
[expr {$k > 0 && $a($k) eq "one"}]
[expr {$k || [error x]}]
[expr {!$k}]
[expr {-$k}]
[expr {abs($k)}]
[expr {$k in {1 2}}]
[expr {"$k" eq {$k}}]
[expr {$k == "\$k"}]
[g [expr {$k-1}]]
[g [expr $k-1]]
[g [expr "$k-1"]]
[g [expr {$k > 2 ? "a" : "b"}]]
[g [expr {1 && $k}]]
[g [expr {0 || $k}]]
[g [expr {$a($k)}]]
[g [expr {"$a($k)"}]]
[g [expr {"{$k}"}]]
[g [expr {[g $k]}]]
[g [expr {[g [expr {$k}]]}]]
[g [expr {$k} + 1]]
[g [expr 1 + {$k}]]
[g [g [g [expr {$k}]]]]
[g [::tcl::mathop::+ $k 1]]
[g [::expr {$k}]]
[::expr {$k}]
[::g [expr {$k}]]
"[expr {$k}] [expr {$k+1}]"
"$k[expr {$k}]"
x[expr {$k}]
[expr {$k}]x
[expr {$k}][expr {$k}]
[format %s [expr {$k}]]
[format "%s" "$k"]
[list $k]
[list [expr {$k}]]
[list {$k} $k]
[list a $a($k) [expr {$k}]]
[list {*}$k]
[list {*}[expr {$k}]]
[list {*}$a($k)]
[concat $k {$k}]
[lindex {a b c d} $k]
[lindex {a b c d} [expr {$k}]]
[lindex $b($k) 0]
[string range abcdef $k end]
[string range abcdef $k [expr {$k+1}]]
[string repeat x [expr {$k}]]
[string map [list a $k] abc]
[string equal $k 1]
[if {$k > 2} {g a} else {g b}]
[if {$k > 2} {g $k} else {g "$k"}]
[if 1 {g $k}]
[if 1 {g [expr {$k}]}]
[g [if {$k > 2} {g a} else {g b}]]
[g [if 1 {g $k}]]
[switch $k {1 {g a} default {g b}}]
[switch -- [expr {$k}] {1 {g a} default {g b}}]
[switch 1 {1 {g $k}}]
[g [switch 1 {1 {g $k}}]]
[subst {$k}]
[subst "$k"]
[subst {$a($k)}]
[subst {[expr {$k}]}]
[g [subst {$k}]]
[eval g $k]
[eval {g $k}]
[eval [list g $k]]
[uplevel 0 {g $k}]
[catch {g $k}]
[catch {error $k} e]$e
[catch {expr {1/($k-1)}}]
[g [catch {expr {1/($k-1)}}]]
[info exists k]
[info exists a($k)]
[g [info exists a($k)]]
[incr k]
[g [incr k]]
[incr k]$k
$k[incr k]
$a([incr k])
[append k z]
[lappend k z]
[set k 5]$k
$k[set k 5]
[array get a $k]
[array size a]$k
[string length [array names a $k]]
[lsort [list $k 2]]
[regexp $k 123]
[regexp {$k} 123]
[regsub 1 $k z]
[string is integer $k]
[string is integer -strict [expr {$k}]]
[info level 0]
[g $k; g x$k]
[g $k; expr {$k}]
[set z $k; g $z]
[set z [expr {$k}]]
[set z [expr {$k}]]$z
[set z $a($k)]
[lindex [list a $k] 1]
[scan $k %d]
[while {$k < 5} {incr k}]$k
[for {set i 0} {$i < $k} {incr i} {append q x}]$q
[dict get {1 one 3 three} $k]
[dict get {1 one 3 three} [expr {$k}]]
[dict create k [expr {$k}]]
[lsearch {1 2 3} $k]
[lrange {a b c d e} $k end]
[linsert {a b} $k x]
[lrepeat [expr {$k}] x]
[apply {x {return $x}} [expr {$k}]]
[apply {{x y} {expr {$x+$y}}} $k [expr {$k}]]
[string cat $k [expr {$k}]]
[string trim "{$k}"]
[string index "{$k}" 1]
[n::h [expr {$k}]]
[::n::h $k]
[namespace eval ::n {h 1}]$k
[namespace eval ::n [list h $k]]
$k\n
"$k\
 z"
[g \
 [expr {$k}]]
[expr {
 $k
}]
$k(
"$k ("
"($k)"
"$c(a b)$k"
"$k)"
"$e([g x])$k"
$($k)
"${ab}$k"
"$c(x[g "1)"])$k"
$a([g 1])$k
$c($k)$c($k)
"$k,$a($k),[g $k],[expr {$k}]"
"#$k"
"$k;$k"
"$a(1) $k"
"$$k"
"$ $k"
$$k
[g $$k]
[string compare [g [expr {$k}]] [g "{$k}"]]
[return $k]
[g [return $k]]
[g [return [expr {$k}]]]
[lassign [list $k] z]$z
[upvar 0 k zz]$zz
[g [expr {[info exists k] ? $k : 0}]]
[g [expr {[info exists k] && $k}]]
[expr {[set k]}]
[g [expr {[set k]}]]
[g [expr {[incr k]}]]$k
[g [expr {$k + [incr k]}]]
[g [expr {[string length $a($k)] + $b($k)}]]
[g [expr {$k*$k}]]
[g [expr {double($k)}]]
[g [expr {max($k,2)}]]
[g [expr {$::a($k)}]]
[lsort -command [list cmp $k] {b a}]
[string match *$k* 123]
[file join $k [expr {$k}]]
[join [list $k $k] [expr {$k}]]
[lmap x {1 2} {expr {$x+$k}}]
[g [lmap x {1 2} {expr {$x+$k}}]]'''
# split honoring continuation lines
vals=[];cur=''
for l in V.split('\n'):
    cur=cur+'\n'+l if cur else l
    if cur.endswith('\\') and not cur.endswith('\\\\') or cur.startswith('[expr {') and cur.count('{')>cur.count('}') : continue
    vals.append(cur);cur=''
C={
'guard':'if {$k <= 0} {return $k}; set k 1; return @',
'dead':'set k 1; return @\nreturn $k',
'over':'set k 5; set k 1; return @',
'plain':'set k 1; return @',
'loop':'foreach i {2 1} {set k $i; if {$i==1} {return @}}; return $k',
'loop2':'foreach i {1 2} {if {$i==2} {return @}; set k $i}; return z',
'switch':'switch -- $k {3 {set k 1; return @} default {return $k}}',
'catch':'set code [catch {set k 1; return @} r]; return $code,$r',
'catchk':'catch {set k 1; return @} r; return $r,$k',
'code':'set k 1; return -code ok @\nreturn $k',
'codeerr':'set k 1; return -code error @\nreturn $k',
'codeei':'if {$k<=0} {return $k}; set k 1; return -code error -errorinfo @ x',
'incr':'if {$k <= 0} {return $k}; incr k -2; return @',
'branch':'if {$k > 5} {set k 4} else {set k 1}; return @',
'call':'set k [g 1]; return @\nreturn $k',
'copy':'set j 1; set k $j; return @\nreturn $k$j',
'while':'while 1 {set k 1; return @}; return $k',
'elseif':'if {$k==0} {return 0} elseif {$k==3} {set k 1; return @}; return $k',
'try':'try {set k 1; return @} finally {set zq 1}; return $k',
'tail':'set k 1; set zq @',
'expr':'set k [expr {$k-2}]; return @\nreturn $k',
'two':'set k 1; if {[g 0]} {return @}; set k 4; return @',
'glob':'global gg; set gg 1; set k $gg; return @\nreturn $gg',
}
P={
'phi':'unset k; if {$q > 5} {set k 4} else {set k 1}; return @',
'phinou':'if {$q > 5} {set k 4} else {set k 1}; return @',
'phi1':'set k 1; if {$q > 5} {set k 4}; return @',
'phisw':'switch $q {3 {set k 1} default {set k 4}}; return @',
'philoop':'set k 1; while {$q > 5} {set k 4; incr q -1}; return @',
'phifor':'set k 3; foreach i $q {set k 1}; return @',
'phicatch':'if {[catch {set k [expr {$q-2}]}]} {set k 4}; return @',
}
C.update(P)
ver=sys.argv[1]
if len(sys.argv)>2: C={c:C[c] for c in sys.argv[2].split(',')}
pre='''array set a {1 one 3 three 2 two 4 four}
array set b {1 1 3 3 4 4}
array set c {1 1 3 3 4 4 x1 xone x3 xthree x1y qq 1,1 oo {{1}} br {"1"} qu {$k} dollar {\\\\1} bs {1 x} sp {a b} ab \\} brc x1) par}
array set {} {1 empty 3 empty3}
set ab AB
set gg 0
proc g x {return $x}
proc cmp {k x y} {string compare $x $y}
namespace eval n {variable d; array set d {1 done 3 dthree}; proc h x {return <$x>}}
'''
def prog(items):
    s=pre
    for n,(c,v) in items:
        s+='proc p%d %s {global a b c {} ab; %s}\n'%(n,'q' if c in P else 'k',C[c].replace('@',v))
    for n,(c,_) in items: s+='puts [list %d [catch {p%d %d} r] $r]\n'%(n,n,7 if c in P else 3)
    return s
def sh(cmd,inp=None):
    try: return subprocess.run(cmd,input=inp,capture_output=True,text=True,timeout=300)
    except subprocess.TimeoutExpired: 
        class R: stdout='TIMEOUT';stderr='';returncode=9
        return R
def run(src):
    r=sh(['tclsh'+ver],src)
    d={}
    cur=None
    for l in r.stdout.split('\n'):
        w=l.split(' ',1)
        if w[0].isdigit() and len(w)>1 and w[1][:1].isdigit(): cur=int(w[0]); d[cur]=w[1]
        elif cur is not None: d[cur]+='\n'+l
    return d,r.stderr
items=list(enumerate([(c,v) for c in C for v in vals]))
os.makedirs('w'+ver,exist_ok=True)
N=len(vals)//2
tot={}
for i in range(0,len(items),N):
    ch=items[i:i+N]; src=prog(ch); f='w%s/%d.tcl'%(ver,i)
    open(f,'w').write(src)
    ref,e=run(src)
    if e: print('REFERR',i,e[:200])
    res={}
    for b in B:
        o=sh([B[b],'opt','--profile','full','--dialect','tcl'+ver,f])
        open(f+'.'+b,'w').write(o.stdout)
        res[b],e2=run(o.stdout)
        if e2 or o.returncode: print('ERR',b,i,o.returncode,o.stderr[-200:],e2[:300])
    for n,(c,v) in ch:
        R=ref.get(n); x=res['before'].get(n)==R; y=res['after'].get(n)==R
        k='ok' if x and y else 'FIXED' if y else 'REGR' if x else 'BOTH'
        tot[k]=tot.get(k,0)+1
        if k!='ok': print(k,n,c,'|',v,'| ref',R,'| b',res['before'].get(n),'| a',res['after'].get(n))
    sys.stdout.flush()
print(tot)
