import subprocess
from concurrent.futures import ThreadPoolExecutor
B='/tmp/claude-0/s/686306925273/scratchpad/bin/'
def run(v,s):
    p=subprocess.run(['tclsh'+v],input=s+'\n',capture_output=True,text=True,timeout=10); return p.stdout,p.stderr.split('\n')[0]
pre='namespace eval ::ns {variable n 60}\n'
A='set c2 X\nset c n\nset k x\nputs $k\nputs $c$c2\n'
P={'full':pre+'proc ::ns::p {} {\n'+A+'}\nputs [::ns::p]\n','no-ns-p':pre+'proc p {} {\n'+A+'}\nputs [p]\n','no-pre':'proc p {} {\n'+A+'}\nputs [p]\n','call':pre+'proc ::ns::p {} {\n'+A+'}\n::ns::p\n',
'emptyns':'namespace eval ::ns {}\nproc ::ns::p {} {\n'+A+'}\n::ns::p\n','emptyns-ind':'namespace eval ::ns {}\nproc ::ns::p {} {\n    '+A.strip().replace('\n','\n    ')+'\n}\n::ns::p\n',
'inside':'namespace eval ::ns {\n    proc p {} {\n        '+A.strip().replace('\n','\n        ')+'\n    }\n}\n::ns::p\n',
'dd3':'proc p {} {\nset n 41\nset v n\nset u 30\ncatch {set n} r; puts $r\nputs $u\nunset v\n}\nputs [p]\n',
'dd3i':'proc p {} {\n    set n 41\n    set v n\n    set u 30\n    catch {set n} r\n    puts $r\n    puts $u\n    unset v\n}\np\n',
'dd3b':'proc p {} {\n    set n 41\n    set v n\n    set u 30\n    puts $n\n    puts $u\n    unset v\n}\np\n',
'plain-first-used':'proc p {} {\n    set a 1\n    set b 2\n    set c 3\n    puts $c\n    puts $a$b\n}\np\n',
'qual':'proc ::p {} {\n    set a 1\n    set b 2\n    set c 3\n    puts $c\n    puts $a$b\n}\np\n'}
def f(j):
    k,s,v,b=j; n=f'z_{k}_{v}_{b}.tcl'; open(n,'w').write(s)
    o=subprocess.run([B+b,'opt','--profile','full','--dialect','tcl'+v,n],capture_output=True,text=True).stdout
    return k,b,v,run(v,s)==run(v,o),o
J=[(k,s,v,b) for k,s in P.items() for b in ('v227','m6') for v in ('8.4','8.5','8.6','9.0','9.1')]
with ThreadPoolExecutor(4) as p: R=list(p.map(f,J))
for k in P:
    for b in ('v227','m6'): print(k,b,' '.join(v+('.' if g else 'X') for K,x,v,g,o in R if (K,x)==(k,b)))
print([o for K,x,v,g,o in R if (K,x,v)==('dd3i','m6','8.4')][0])
T='''puts [if 1 {gets stdin a}]
set r [if 1 {gets stdin a}]
set r [if 1 {set b $a}]
puts [set b $a]
if {[set b $a] ne {}} {puts x}
regexp {.*} $a b
set n [regexp {.*} $a b]
if {[regexp {.*} $a b]} {puts x}
set n [gets stdin a]
puts [gets stdin a]
if {[gets stdin a] >= 0} {puts x}
while {[gets stdin a] >= 0} {break}
if {[catch {gets stdin a}]} {puts x}
puts [catch {gets stdin a}]
set r [catch {gets stdin a}]
gets stdin a
set b $a'''.split('\n')
for t in T:
    w='b' if (' b' in t or '{set b' in t) else 'a'
    s='proc p {z} {\n'+('    gets stdin a\n' if w=='b' else '')+f'    {t}\n    eval ${w}\n}}\np 1\n'; open('T.tcl','w').write(s)
    c={b:subprocess.run([B+b,'diag','--dialect','tcl8.6','T.tcl'],capture_output=True,text=True).stdout.count('T100') for b in ('v227','m6','j1','j5')}
    r=subprocess.run(['tclsh8.6','T.tcl'],input='puts pwned\nputs pwned\n',capture_output=True,text=True).stdout.split('\n')
    print(c,'runs' if 'pwned' in r else 'NO',t)
