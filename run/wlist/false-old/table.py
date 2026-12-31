import subprocess,re
PR='proc su {n args} {upvar 1 $n v; set v 1}\nproc sg {n} {uplevel 1 [list set $n 1]}\n'
T=['{*}[list set b 1]','{*}[list set b 1]\nset z 1','eval [list puts x]\n{*}[list set b 1]','{*}[list lassign {1 2} b d]','catch {{*}[list set b 1]}','{*}{set b 1}','set l [list set b 1]\n{*}$l','{*}[list su b]','{*}[list incr b]','{*}[list foreach b {1 2} {}]','if 1 {{*}[list set b 1]}','{*}[linsert {b 1} 0 set]','set {*}[list b 1]',
'try {su b} finally [list incr a]','try {su b} finally {incr a}','try {sg b} finally [list incr a]','try {set b 1} finally [list incr a]','su b\ntry {set w 1} finally [list incr a]','try {su b} on error {} [list incr a]','try {su b} finally [list puts x]','catch {su b}\neval [list incr a]','try {eval {set b 1}} finally [list incr a]','try {foreach b {1 2} {}} finally [list incr a]','try {lassign {1 2} b} finally [list incr a]']
F=[]
for i,t in enumerate(T):
    for w,(p,q) in {'t':('',''),'p':('proc go {c} {\n','}\ngo 0\n')}.items():open(f'e{i:02}{w}.tcl','w').write(PR+p+t+'\nputs $b\n'+q);F.append(f'e{i:02}{w}.tcl')
B=('v227','rust','p7h','p9c','p9e','p9e2');R={b:set(re.findall(r'(?m)^(?:\S*/)?(e\d\d[tp])\.tcl:\S+ \w+ +W210 [^\n]*\bb\b',subprocess.run([f'/home/user/bin/tcl-{b}','diag','--enable','W210','--dialect','tcl8.6']+F,capture_output=True,text=True).stdout)) for b in B}
ok=lambda f:subprocess.run(['tclsh8.6',f],capture_output=True).returncode==0
print('file scope / procedure:',*B,'| tclsh')
for i,t in enumerate(T):print('   '.join('/'.join('W' if f'e{i:02}{w}' in R[b] else '-' for w in 'tp') for b in B),'  ','ok ' if ok(f'e{i:02}t.tcl') and ok(f'e{i:02}p.tcl') else 'fails',repr(t))
