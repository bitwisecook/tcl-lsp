import subprocess,os,itertools
B=os.path.expanduser('~/src/tcl-lsp-steward/bin/');os.makedirs('/tmp/steward-five',exist_ok=True);os.chdir('/tmp/steward-five')
P={}
# 2999 binary format
for sp in 'a A b B h H c s S t i I n w W m f r R d q Q x X @ u'.split():
    for cnt in ('','2','*'):
        for v in ('{1 2}','{}','{{2}}','3','1.5','abc','{0x1F 7}'):
            P.setdefault(('2999',sp),[]).append(f'puts [list {{{sp}{cnt} {v}}} [catch {{binary scan [binary format {sp}{cnt} {v}] H* h; set h}} m] $m]')
for a in ('1e400','1e-50','01','0o17','NaN','Inf','1e39','-0.0','1_000','0b11',"{ 2 }"):
    P.setdefault(('2999','num'),[]).append(''.join(f'puts [list {s} {{{a}}} [catch {{binary scan [binary format {s} {{{a}}}] H* h; set h}} m] $m]\n' for s in 'fdiwc'))
# 3004
for j in ('break','continue','return 7','error x','return -code 5 z'):
    for f in ('set x [%s]','list a [%s]','puts "q[%s]"','expr {1+[%s]}','expr [%s]','set y a[%s]b; set z 1','string length [%s]','if {[%s]} {puts t}','lindex {a b} [%s]','eval {set x [%s]}','subst {a[%s]b}'):
        c=f%j
        P.setdefault(('3004','C54'),[]).append(f'set r {{}}\nforeach i {{1 2 3}} {{lappend r $i; {c}; lappend r after}}\nputs $r')
        P[('3004','C54')].append(f'set r {{}}\nfor {{set i 0}} {{$i<3}} {{incr i}} {{lappend r [catch {{{c}}} m] $m}}\nputs $r')
        P[('3004','C54')].append(f'proc p {{}} {{set r {{}}; set i 0; while {{$i<3}} {{incr i; lappend r $i; {c}; lappend r after}}; return $r}}\nputs [catch {{p}} m]:$m')
for t in ('1e300','01','1e400','1e-400','0x10','1.0','1.50',' 7 ','007','08','abc','0b11','0o17','1e5','-0','+5','.5','5.','1_0','true','NaN','inf','12345678901234567890','{}'):
    for f in ('expr {$t}','expr $t','expr {($t)}','expr {[set t]}','expr {1?$t:0}','expr {+$t}','expr {$t+0}','expr {"$t"}'):
        P.setdefault(('3004','C159'),[]).append(f'set t {{{t}}}\nputs [list [catch {{{f}}} m] $m]\nproc p t {{{f}}}\nputs [list [catch {{p $t}} m] $m]')
# 3011
for pr in ('0','1','6','12','17','','18','x'):
    P.setdefault(('3011','prec'),[]).append(f'puts [catch {{set tcl_precision {{{pr}}}}} m]:$m\n'+'\n'.join(f'puts [expr {{{e}}}]' for e in ('1.0/3','0.1+0.2','1e20*3','2.0','100000000000.5*1','double(3)','1e-7/3'))+'\nputs [list [expr 1.0/3] [lindex [list [expr 2.0/3]] 0]]\nproc f {} {return [expr 1.0/7]}\nputs [f]\nputs [string length [expr 1.0/3]]')
for l in ('{a b c}','{a {b c}}','{a "b}','a{','{a {b}c}','{}','{1.0 0x10 01}','{a\\ b}','{a;b}','{#a b}'):
    for f in ('foreach x $l {lappend r <$x>}','foreach {x y} $l {lappend r <$x,$y>}','foreach x $l y $l {lappend r <$x$y>}','foreach x $l break','lappend r [llength $l]','lappend r [lindex $l 0]','lappend r [lrange $l 0 end]','lappend r [lsort $l]','lappend r [join $l -]','lappend r $l; lappend l z; lappend r $l'):
        P.setdefault(('3011','list'),[]).append(f'set r {{}}\nset l {{{l}}}\nputs [catch {{{f}}} m]:$m\nputs $r' if l.count("{")==l.count("}") else f'set r {{}}\nset l "a\\{{"\nputs [catch {{{f}}} m]:$m\nputs $r')
for n in ('01','0x10','1e2','1.10','+4',' 3','1e400','0.10'):
    P.setdefault(('3011','held'),[]).append(f'set v {{{n}}}\ncatch {{expr {{$v+1}}}}\nputs <$v>\ncatch {{incr v 0}}\nputs <$v>[string length $v]\nset w {{{n}}}; set a($w) 1; catch {{expr {{$w*2}}}}; puts [array names a]:[string index $w 0]:[string equal $w {{{n}}}]\nputs [list $w [lindex [list $w] 0]]\nforeach q $w {{catch {{expr {{$q+0}}}}; puts <$q>}}')
# 3016
for r in (r'\x41',r'\x4',r'\x141',r'\x0041',r'a\x62c',r'\x',r'\xg',r'[\x41-\x43]+',r'\x4142',r'\u0041',r'\u41',r'\x00000041',r'\xFFF41',r'\x41B',r'\U00000041'):
    for s in ('A','xA','abc','B','AB','\\u0141','ABC','x','xg','x4','\\x04','A42','AB2'):
        for c in ('regexp -inline --','regexp -indices -inline --'):
            P.setdefault(('3016','re'),[]).append(f'puts [catch {{{c} {{{r}}} "{s}"}} m]:$m\nputs [catch {{regsub -all -- {{{r}}} "{s}" <&> o}} m]:$m\nputs [string length $o]\nputs [catch {{lsearch -regexp [list q "{s}"] {{{r}}}}} m]:$m\nputs [catch {{switch -regexp -- "{s}" {{{{{r}}} {{set k 1}} default {{set k 0}}}}}} m]:$m')
def run(c):
    try:r=subprocess.run(c,capture_output=True,timeout=25,stdin=subprocess.DEVNULL);return r.returncode,r.stdout,r.stderr
    except subprocess.TimeoutExpired:return 99,b'',b''
from concurrent.futures import ThreadPoolExecutor
J=[(v,k,i,s) for k,L in P.items() for i,s in enumerate(L) for v in ('8.4','8.5','8.6','9.0','9.1')]
def f(a):
    v,k,i,s=a;p=f'{v}-{k[0]}-{k[1].replace("@","at")}-{i}.tcl';open(p,'w').write(s+'\n');w=run([B+'tclsh'+v,p]);o={}
    for b in ('p5','rt5'):
        for r,c in (('vm',[B+'tclvm-'+b,'--tcl-version',v,p]),('rs',[B+'run_script-'+b,'--tcl-version',v,'--quiet',p])):
            g=run(c);o[r+'-'+b]=(g[1]==w[1] and (g[0]==0)==(w[0]==0),g)
    return v,k,i,w,o
import collections
T=collections.defaultdict(lambda:collections.Counter());E=collections.defaultdict(list)
with ThreadPoolExecutor(8) as e:
    for v,k,i,w,o in e.map(f,J):
        T[k]['n']+=1
        for x,(ok,g) in o.items():
            if not ok:T[k][x]+=1;E[k,x].append((v,i,w[1][-160:],g[1][-160:],w[2][-80:],g[2][-80:]))
for k in T:print(k,dict(T[k]))
for k in E:
    if k[1].endswith('-p5'):
        print('##',k,collections.Counter(a[0] for a in E[k]))
        for a in E[k][:5]:print('  ',a)
