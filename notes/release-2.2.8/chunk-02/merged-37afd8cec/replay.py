import subprocess,sys,collections
B=sys.argv[1]
def run(s):
    r=subprocess.run(['tclsh8.6'],input=s,capture_output=True,text=True,timeout=10); return r.stdout,(r.stderr.splitlines() or [''])[0]
def opt(s,d='tcl8.6'):
    r=subprocess.run([B,'opt','--profile','full','--dialect',d,'--source',s],capture_output=True,text=True); return r.stdout
def diag(s,d='tcl8.6'):
    o=subprocess.run([B,'diag','--dialect',d,'--source',s],capture_output=True,text=True).stdout
    return [l.split(' warning ')[-1].split(' hint ')[-1].split()[0]+' '+':'.join(l.split(':')[1:3])+' '+(l.split("'")[1] if "'" in l else '') for l in o.splitlines() if l.startswith('<inline')]
P=lambda b,a='':'proc p {} {%s}\nputs [p%s]\n'%(b,a)
Q=lambda b:'proc p {} {%s}\np\n'%b
M=[(3337,"array set a {1 one}\nproc p {} {global a; set k 1; return $a($k)\nreturn $k}\nputs [p]"),
(3368,"proc g x {return $x}\nproc f {p} {\n if {$p <= 0} {return $p}\n set p 7\n return [g [expr {$p-1}]]\n}\nputs [f 3]"),
(3372,Q('set n 41; set \\x6e 5; puts $n')),(3375,P('set {a(x y)} 1; set z $a(x\\ y); return $z'))]
M+=[(3383,Q(b)) for b in ['set a 3; set \\x61 5; puts $a','set a 3; incr \\x61; puts $a','set a 3; puts [set \\x61]; set a 4; puts $a','set a 3; puts [info exists \\x61]','set a 3; set "\\x61" 5; puts $a']]+[(3383,'set g 1\nset \\x3a:g 5\nputs $g')]
M+=[(3463,Q('set i 0; subst {%s}; puts $i'%t)) for t in ['x {[set i 7]}','x {[incr i]}','x [set i 7]','{[incr i]}']]+[(3463,Q('set i 0; puts "x {[incr i]}"; puts $i')),(3463,Q('set i 0; puts "a;[incr i]"; puts $i')),(3463,Q('set i 0; puts "x #[incr i]"; puts $i'))]
M+=[(3464,P(b)) for b in ['array set a {1 x}; set k 1; return -code ok $a([expr {$k}]); return $k','array set a {1 x}; set k 1; return -code ok $a($k); return $k','array set a {1 x}; set k 1; return $a([expr {$k}]); return $k']]
G='proc g x {return $x}\n'
M+=[(3423,G+'proc p k {\n if {$k == 0} {return 0}\n set k 1\n %s\n}\nputs [p 3]'%b) for b in ['puts [expr {$k} + 1]','puts [expr {$k} + {$k}]','puts [expr {$k} * 2 + 1]','puts [g [expr 1 + {$k}]]','return "x[expr {$k} + 1]"','set r [g [expr {$k} + 1]]; return $r','puts [expr {$k}]']]
M+=[(3422,'proc p1 k {set j 1; set k $j; return [expr {0 || $k}]}\nproc p2 k {set j 1; set k $j; return z}\nputs [p2 3]')]
bad=collections.Counter()
for n,s in M:
    a,b=run(s),run(opt(s)); ok=a==b and a[1]==''; bad[n]+=not ok
    print(n,'ok ' if ok else 'BAD',repr(a),repr(b) if not ok else '')
D=[(3337,'proc p {k} {global a; set i $k; return $a($i)}',[]),(3337,'proc p {k} {global a; set i $k; return "x$a($i)"}',[]),(3337,'proc p {} {global a; set i 0; return $a([expr {$i}])}',[]),(3337,'proc p {} {global a; return $a([string length $u])}',['W210 u']),(3337,'proc p {} {global a; puts $a([info exists x])}',[]),
(3254,'set \\x79 1\nputs $y',[]),(3375,'proc p {} {set {a(x y)} 1; set z $a(x\\ y); return $z}',[]),
(3373,'proc a {} { regsub b $n X n; return $n }\na',['W210 n']),(3373,'proc a {} { lassign $n n; return $n }\na',['W210 n']),(3373,'proc a {} { foreach n $n { puts $n } }\na',['W210 n']),
(3466,'proc p {} {\n subst -nocommands {[set i 7]}\n puts $i\n}\np',['W210 i']),(3466,'proc p {} {\n subst -nocommands {{[set i 7]}}\n puts $i\n}\np',['W210 i']),(3466,'proc p {} {\n subst {[set i 7]}\n puts $i\n}\np',[]),
(3467,'catch {info exists x} h\nputs $h',[]),(3467,'catch {info exists x}',[]),(3513,'proc p {t} {\n $t walk root -type dfs n {\n puts [$t depth $n]\n }\n}',[]),(3513,'proc p {q} {\n $q query tree withatt type terminal over n {\n puts $n\n }\n}',[])]
for d in ('tcl8.4','tcl8.5','tcl8.6','tcl9.0','tcl9.1'):
  for n,s,w in D:
    if d=='tcl8.4' and 'lassign' in s: continue
    g=[x.split()[0]+' '+x.split()[2] for x in diag(s,d) if x[:4] in('W210','W211','W220')]; ok=g==w; bad[n]+=not ok
    if not ok or d=='tcl8.6': print(n,d,'ok ' if ok else 'BAD',g,'expected',w)
print({k:v for k,v in bad.items() if v} or 'all right')
