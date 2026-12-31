"""elem.py SERVER : renames of an array whose uses have a computed element, checked in tclsh."""
import sys,pathlib,tempfile,subprocess
sys.path[:0]=['/home/user/tcl-lsp/.claude/skills/tcl-probe']; import tcl_probe as T
U={ # each prints something that depends on the array
'incr':'incr arr($k); puts $arr(x)','append':'append arr($k) 1; puts $arr(x)','lappend':'lappend arr($k) 1; puts $arr(x)',
'set':'set arr($k) 7; puts $arr(x)','setr':'puts [set arr($k)]','exists':'puts [info exists arr($k)]','existse':'if {![info exists arr($k)]} {puts no} else {puts yes}',
'unset':'unset arr($k); puts [array size arr]','unsetn':'unset -nocomplain arr($k) arr(q$k); puts [array size arr]',
'anames':'puts [array names arr $k*]','aget':'puts [array get arr $k]','aset':'array set arr [list $k 9]; puts $arr(x)','aunset':'array unset arr $k; puts [array size arr]','aexists':'puts [array exists arr]',
'upvar0':'upvar 0 arr($k) y; incr y; puts $arr(x)','vtrace':'trace add variable arr($k) write {apply {args {puts T}}}; set arr(x) 3; trace remove variable arr($k) write {apply {args {puts T}}}; set arr(x) 4; puts [trace info variable arr($k)]',
'vwait':'after 1 {set ::done 1}; vwait ::done; puts $arr($k)','catch':'catch {expr 1} arr($k); puts $arr(x)','foreach':'foreach arr($k) {1 2} {puts $arr(x)}','lassign':'lassign {5 6} arr($k) b; puts $arr(x)','scan':'scan 12 %d arr($k); puts $arr(x)','regexp':'regexp {a} bab arr($k); puts $arr(x)','regsub':'regsub a bab c arr($k); puts $arr(x)','gets':'set f [open [info script]]; gets $f arr($k); close $f; puts [string length $arr(x)]',
'lset':'set arr($k) {1 2}; lset arr($k) 0 9; puts $arr(x)','dictset':'set arr($k) {}; dict set arr($k) a 1; puts $arr(x)','dictincr':'set arr($k) {}; dict incr arr($k) a; puts $arr(x)','dictwith':'set arr($k) {q 1}; dict with arr($k) {puts $q}',
'binary':'binary scan A c arr($k); puts $arr(x)','expr':'puts [expr {$arr($k)+1}]','two':'incr arr($k$k) ; puts [array size arr]','cmd':'incr arr([string trim $k]); puts $arr(x)','comma':'set arr($k,1) 2; puts [info exists arr($k,1)]','nested':'puts [info exists arr($arr2($k))]'}
G={'gvwait':('after 1 {set arr(x) 3}; vwait arr($k); puts $arr(x)',),'gq':('puts [info exists ::arr($k)]; incr ::arr($k); puts $::arr(x); unset ::arr($k)',),'gtrace':('trace add variable ::arr($k) write {apply {args {puts T}}}; set arr(x) 3',)}
P={}
for n,u in U.items():
    P['p.'+n]=f'proc f k {{\n array set arr {{x 1 y 2}}\n array set arr2 {{x y}}\n {u}\n}}\nf x\n'
    P['t.'+n]=f'array set arr {{x 1 y 2}}\narray set arr2 {{x y}}\nset k x\n{u}\n'
    P['g.'+n]=f'array set arr {{x 1 y 2}}\narray set arr2 {{x y}}\nproc f k {{\n global arr arr2\n {u}\n}}\nf x\nputs [lsort [array names arr]]\n'
    P['n.'+n]=f'namespace eval n {{variable arr; array set arr {{x 1 y 2}}; variable arr2; array set arr2 {{x y}}}}\nproc n::f k {{\n variable arr\n variable arr2\n {u}\n}}\nn::f x\nputs [lsort [array names n::arr]]\n'
for n,(u,) in G.items():
    P['g.'+n]=f'array set arr {{x 1 y 2}}\nproc f k {{\n global arr\n {u}\n}}\nf x\nputs [lsort [array names arr]]\n'
P['u.upvar1']='proc g {n k} {upvar 1 ${n}($k) v; incr v}\nproc f k {\n array set arr {x 1}\n g arr $k; puts $arr(x)\n}\nf x\n'
P['u.upvarg']='array set arr {x 1}\nproc f k {upvar #0 arr($k) v; incr v}\nf x; puts $arr(x)\n'
P['u.nsupvar']='namespace eval n {variable arr; array set arr {x 1}}\nproc f k {namespace upvar n arr($k) v; incr v}\nf x; puts $n::arr(x)\n'
P['u.global']='array set arr {x 1}\nproc f k {global arr; set arr($k) 5; global arr; puts $arr(x)}\nf x\nputs $arr(x)\n'
P['u.variable']='namespace eval n {variable arr; set arr(x) 1; proc f k {variable arr; append arr($k) 5; puts $arr(x)}}\nn::f x\nputs $n::arr(x)\n'
P['u.upvarloc']='proc f k {\n array set arr {x 1}\n upvar 0 arr($k) a arr(y) b\n set a 4; set b 5; puts $arr(x)$arr(y)\n}\nf x\n'
P['u.upvarlev']='proc f k {\n array set arr {x 1}\n set c {upvar 1 arr($k) v; incr v}\n g $k\n puts $arr(x)\n}\nproc g k {upvar 1 arr($k) v; incr v}\nf x\n'
P['u.lappendns']='namespace eval n {variable arr; set arr(x) 1}\nproc f k {lappend n::arr($k) 5; incr ::n::arr(q$k); puts [lsort [array names ::n::arr]]}\nf x\n'
P['u.arrget']='proc f k {\n array set arr {x 1 y 2}\n foreach {a b} [array get arr $k*] {puts $a$b}\n puts [array size arr][array names arr -exact $k]\n array unset arr $k\n puts [array exists arr][array size arr]\n}\nf x\n'
import re
def run(t,v='8.6'):
    f=pathlib.Path(tempfile.mkdtemp())/'main.tcl'; f.write_text(t)
    r=subprocess.run([f'/root/.local/bin/tclsh{v}',str(f)],capture_output=True,text=True,timeout=20); return r.returncode,r.stdout,f
cnt={}
for n,t in P.items():
    if len(sys.argv)>2 and not re.search(sys.argv[2],n): continue
    b=run(t)
    if b[0]: print('BASE',n); continue
    m=re.search(r'\barr\b',t); l=t.count('\n',0,m.start()); c=m.start()-(t.rfind('\n',0,m.start())+1)
    with T.LspSession(b[2].parent,pathlib.Path(sys.argv[1]),60) as s:
        r=T.op_rename(s,s.open(b[2],'tcl8.6'),{'line0':l,'col0':c},'zq')
    if r.get('error'): k='refused'; x=r['error'][:200]
    elif not r['locations']: k='none'; x=''
    else:
        L=t.split('\n')
        for e in sorted(r['locations'],key=lambda e:(e['line0'],e['col0']),reverse=True): L[e['line0']]=L[e['line0']][:e['col0']]+e['new_text']+L[e['line0']][e['end_col0']:]
        o='\n'.join(L); a=run(o); k='ok' if a[:2]==b[:2] else 'BREAK'; x='' if k=='ok' else o
        if k=='ok' and re.search(r'(?<!\w)arr(?!\w|ay)',o): k='ok-left'; x=o
    cnt[k]=cnt.get(k,0)+1
    if k!='ok': print(k,n,x)
print(cnt)
