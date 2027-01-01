# W210: scripts that commands build, operands, returns, helpers that unset, empty loops. Truth: tclsh 8.6 over several values of c.
import sys,os,random,re,subprocess,tempfile,json
from concurrent.futures import ThreadPoolExecutor
B=sys.argv[1].split(',');N=int(sys.argv[2]);S=int(sys.argv[3]) if len(sys.argv)>3 else 0
T=os.environ.get('TCLSH','/tmp/steward-sets/bin/tclsh8.6')
H='''proc run {s} {uplevel 1 $s}
proc run2 {s} {catch {uplevel 1 $s}}
proc rung {s} {uplevel #0 $s}
proc setter {n} {upvar 1 $n v; set v 1}
proc maybe {n c} {if {$c eq 1} {upvar 1 $n v; set v 1}}
proc look {n} {upvar 1 $n v; info exists v}
proc setu {n} {uplevel 1 [list set $n 1]}
proc early {n c} {upvar 1 $n v; if {$c eq 1} {return}; set v 1}
proc log {args} {return 0}
proc drop {} {unset -nocomplain ::b ::d}
proc dropif {c} {if {$c eq 1} return; unset -nocomplain ::b}
proc fail {} {error no}
'''
W=['incr %s','set %s 1','append %s x','lappend %s 1','setter %s','setu %s','look %s','log %s','scan $c %%d %s','regexp {^(.)$} $c %s','maybe %s $c','early %s $c','unset -nocomplain %s','incr z','puts $c','error $c','set z $c','global %s','variable %s','foreach %s {1 2} {}','lassign {1} %s','array set %s {x 1}','fail','return 1','string length $c','dict set %s a 1']
def built(R,w):
    L='[list '+w+']' if '{}' not in w or 1 else w
    return R.choice([L,L,L,'[concat '+w+']','[concat [list '+w+']]','{'+w+'}','{'+w+'}','"'+w+'"','[list run {'+w+'}]','[list run2 {'+w+'}]','[list [namespace which '+w.split()[0]+'] '+' '.join(w.split()[1:])+']','[list switch $c [list 0 {'+w+'} default {log}]]','[list switch -- $c 1 {'+w+'}]','[list if {$c eq 1} {'+w+'}]','[list eval ['+ 'list '+w+']]','[list uplevel 0 {'+w+'}]','[list namespace eval :: {'+w+'}]'])
def mid(R,n):
    w=R.choice(W);w=w%n if '%s' in w else w.replace('%%','%')
    b=built(R,w);o=built(R,R.choice(['incr z','log $c','puts $c','set z 1']))
    return R.choice([f'catch {b}',f'catch {b}',f'catch {b} m',f'eval {b}',f'uplevel 0 {b}',f'uplevel #0 {b}',f'catch {{uplevel #0 {b}}}',f'catch {{eval {b}}}',f'run {b}',f'run2 {b}',f'rung {b}',f'if {{$c eq 1}} {b}',f'if {{$c eq 1}} {{{w}}}',f'if {{$c eq 1}} {{eval {b}}} else {{eval {o}}}',f'foreach k {{1 2}} {b}',f'foreach k [list] {{{w}}}',f'foreach k [list] {b}',f'foreach k {{}} {{{w}}}',f'foreach k [lrange {{1 2}} 5 end] {{{w}}}',f'try {b} on error m {{}}',f'try {b} on error m {{}} finally {o}',f'try {{{w}}} trap {{X}} {{m o}} {{}} on error m {{}}',f'switch $c 1 {b} default {o}',f'switch -- $c [list 1 {{{w}}} default {{log}}]',f'namespace eval :: {b}',f'{{*}}[list {w}]' ,f'catch {{{{*}}[list {w}]}}',f'while 1 {{catch {b}; break}}',f'lmap k {{}} {b}','dict for {i j} [list 1 $c] '+b,f'after 0 {b}',f'time {b} 1',f'set l {{1 2}}; if {{[llength $l] > 1}} {{{w}}}',f'set l {{}}; if {{[llength $l] > 1}} {{{w}}}',f'set f 0; if {{$f}} {{{w}}}',f'set f 1; if {{$f}} {{{w}}}','drop','dropif $c',f'set {n} 1',f'set {n} 1; unset {n}',f'set {n} 1; {{*}}[list unset {n}]',f'set {n} 1; catch [list unset {n}]',f'set {n} 1; drop',w])
def read(R,n):
    return R.choice([f'puts ${n}']*3+[f'set y [set q 1; string length ${n}]',f'return [set q 1; string length ${n}]',f'return [set {n}]',f'return [expr {{[scan $c %c {n}] + ${n}}}]',f'puts [expr {{[scan $c %c {n}] > 0 && ${n} > 0}}]',f'puts [expr {{[info exists {n}] && ${n} ne {{}}}}]',f'puts [expr {{[info exists {n}] ? ${n} : 0}}]',f'puts [expr {{[regexp {{^.$}} $c {n}] || ${n} eq {{}}}}]',f'puts [list [scan $c %c {n}] ${n}]',f'puts [list [if {{$c eq {{b}}}} {{scan $c %c {n}}}] ${n}]',f'puts "[regexp {{^.$}} $c {n}] ${n}"',f'if {{${n} eq {{}}}} {{puts 1}}',f'expr {{${n} + 1}}',f'log a ${n}',f'return [log $c; list ${n}]',f'if {{[set {n} 1] && ${n}}} {{puts 1}}',f'puts [expr {{[regexp b $c {n}] + ${n}}}]',f'catch {{puts $b}}' if n!='b' else f'puts [list [set q $c] ${n}]'])
def prog(R,k):
    n='b';st=[mid(R,R.choice(['b','b','b','d'])) for _ in range(R.randint(1,3))]+[read(R,n)]
    if R.random()<.15:st.append(read(R,n))
    if k=='proc':
        pre=R.choice(['','','    global b\n','    set b 1; unset b\n','    variable b\n'])
        return H+'proc p {c} {\n    set z 0\n'+pre+''.join('    '+s+'\n' for s in st)+'}\n','p $C\n'
    if k=='top':return H+'set z 0\nset c $C\n'+'\n'.join(st)+'\n',''
    cs=R.choice(['','',' -constraints foo'])
    first=R.random()<.4
    t='package require tcltest\n'+H+'set c $C\nset z 0\n'+R.choice(['','set on 0\nif {$on} {tcltest::testConstraint foo 0} else {tcltest::testConstraint foo 1}\n','tcltest::testConstraint foo 1\n'])
    if first:t+=f'tcltest::test a-1 {{}}{cs} -body {{{R.choice(["set b 1","incr b","set b 1; drop","unset -nocomplain b","set d 1"])}}} -match glob -result *\n'
    return t+f'tcltest::test a-2 {{}}{R.choice([cs,cs,""])} -body {{\n'+''.join('    '+s+'\n' for s in st)+'} -match glob -result *\n',''
def one(i):
    R=random.Random(S*1000003+i);k=['proc','top','test'][i%3];P,call=prog(R,k);d=tempfile.mkdtemp(prefix='steward-w3-');bad=False;ran=False
    for v in ('0','1','b','xy',''):
        f=d+'/t.tcl';open(f,'w').write(f'set C {{{v}}}\n'+P+call)
        try:r=subprocess.run([T,f],capture_output=True,text=True,timeout=10,cwd=d)
        except Exception:continue
        o=r.stdout+r.stderr;ran=True
        if re.search(r'can\'t read "b": no such variable',o):bad=True
    res={}
    src=P.replace('$C','[lindex $argv 0]')+call.replace('$C','[lindex $argv 0]')
    open(d+'/t.tcl','w').write(src)
    for b in B:
        try:o=subprocess.run(['tcl-'+b,'diag',d+'/t.tcl'],capture_output=True,text=True,timeout=30);o=o.stdout+o.stderr
        except Exception:o='TIMEOUT'
        res[b]=bool(re.search(r"W210.*'b'",o)) if 'panicked' not in o and o!='TIMEOUT' else 'CRASH'
    subprocess.run(['rm','-r',d]);return i,k,bad,res,src
with ThreadPoolExecutor(int(os.environ.get('J','2'))) as X:A=list(X.map(one,range(N)))
C={}
for i,k,bad,res,src in A:
    for b in B:C[(b,k,'fails' if bad else 'runs',res[b])]=C.get((b,k,'fails' if bad else 'runs',res[b]),0)+1
for key in sorted(C,key=str):print(*key,C[key])
new,old=B[-1],B[-2]
L={'lost':[],'newfalse':[],'gained':[],'fixedfalse':[]}
for i,k,bad,res,src in A:
    if bad and res[old] and not res[new]:L['lost'].append(i)
    if not bad and res[new] and not res[old]:L['newfalse'].append(i)
    if bad and res[new] and not res[old]:L['gained'].append(i)
    if not bad and res[old] and not res[new]:L['fixedfalse'].append(i)
print({k:len(v) for k,v in L.items()});D={a[0]:a for a in A}
r0=B[0];print('of lost, also silent in',r0,sum(not D[i][3][r0] for i in L['lost']),'; of newfalse, also in',r0,sum(bool(D[i][3][r0]) for i in L['newfalse']))
for k in ('lost','newfalse'):
    for i in sorted(L[k],key=lambda i:len(D[i][4]))[:int(os.environ.get('SHOW','14'))]:
        s=D[i][4].replace(H,'');print('##',k,i,D[i][1],D[i][3]);print(s)
