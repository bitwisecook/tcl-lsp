import subprocess,os,itertools
T='/home/user/w3369/target/debug/tcl'; B='/home/user/w3369/tmp'
V={'8.4':'8.4.20','8.5':'8.5.19','8.6':'8.6.18','9.0':'9.0.5','9.1':'9.1.0'}
def sh(v,src):
    d=f'{B}/tcl{V[v]}'; p='/tmp/rp/x.tcl'; open(p,'w').write(src)
    r=subprocess.run([d+'/unix/tclsh',p],capture_output=True,text=True,timeout=20,env={'TCL_LIBRARY':d+'/library','LD_LIBRARY_PATH':d+'/unix','PATH':'/usr/bin'})
    return r.stdout,r.stderr.split('\n')[0],r.returncode
def opt(src,d,prof):
    p='/tmp/rp/y.tcl'; open(p,'w').write(src)
    r=subprocess.run([T,'opt','--profile',prof,'--dialect',d,p],capture_output=True,text=True); return r.stdout
P={}
P['3369 O126']='proc g {} {set c uplevel; $c 1 {puts [info exists k]}}\nproc f {n} {set k $n; g; return x}\nputs [catch {f 2} m]$m\n'
P['3369 O125']='proc f {n} {set c uplevel; set k $n; if {$n == 0} {foreach a 1 {$c 1 {puts [info exists k]}}; return x}; f [expr {$n-1}]}\nputs [catch {f 2} m]$m\n'
O='oo::class create A {\n    method show {v} {%s}\n    method f {n} {set k $n; %s; return x}\n}\nputs [catch {[A new] f 2} m]$m\n'
for i,(b,c) in enumerate([('upvar 1 $v z; puts $z','my show k'),('upvar 1 k z; puts $z','my show k'),('uplevel 1 {puts [info exists k]}','my show k'),('upvar 1 $v z; puts $z','set r [my show k]'),('upvar 1 k z; puts [info exists z]','my show k')]): P[f'3394 {i}']=O%(b,c)
g='proc g {} {set k 7; return [%s]}\nputs [g]\n'
for i,h in enumerate(['return [uplevel 1 {set k}]','return [uplevel 1 set k]','return [uplevel 1 [list set k]]','return [uplevel 1 {expr {$k+1}}]','return [uplevel {set k}]','return "x[uplevel 1 {set k}]"','set v [uplevel 1 {set k}]; return $v','puts [uplevel 1 {set k}]','if {[uplevel 1 {info exists k}]} {return y}; return n','return [uplevel 1 {info exists k}]']): P[f'3478 {i}']='proc h {} {%s}\n'%h+g%'h'
P['3478 b']='proc h {b} {return [uplevel 1 $b]}\n'+g%'h {set k}'
P['3478 O109']='proc h {} {return [uplevel 1 {set k}]}\nproc g {} {set k 7; puts [h]; set k 8; return $k}\nputs [g]\n'
bad=n=0
for k,s in P.items():
    for v in V:
        if k.startswith('3394') and v in('8.4','8.5'): continue
        a=sh(v,s)
        for prof in('readability','standard','full','aggressive'):
            b=sh(v,opt(s,'tcl'+v,prof)); n+=1
            if a!=b: bad+=1; print('BAD',k,v,prof,a,b)
        if v=='8.6': print(k,a)
print('runs',n,'bad',bad)
I={}
I['3393']='proc p {n} { upvar 1 $n x; log local0. $x }\nwhen HTTP_REQUEST {\n    set d 0\n    call p d\n}\n'
s='proc r {n} { log local0. $n }\nproc s {n} { log local0. $n }\nwhen HTTP_REQUEST {\n    %s\n    call $q d\n}\n'
I['3452 a']=s%'if {[HTTP::uri] eq "/a"} { set q r } else { set q s }'
I['3452 b']=s%'set q r'
I['3452 c']=s%'set q [string range [HTTP::uri] 1 end]'
I['3457 a']='proc put {n} {\n    upvar 1 $n v\n    set v blue\n}\nwhen HTTP_REQUEST {\n    set color red\n    call put color\n    log local0. "write $color"\n}\n'
I['3457 b']='proc bump {n} {\n    upvar 1 $n v\n    incr v\n}\nwhen HTTP_REQUEST {\n    set hits 1\n    call bump hits\n    if {$hits == 1} { log local0. "one" } else { log local0. "two" }\n}\n'
for k,s in I.items():
    print('=====',k); print(opt(s,'f5-irules','full'))
    p='/tmp/rp/z.irul'; open(p,'w').write(s)
    print(subprocess.run([T,'diag','--dialect','f5-irules',p],capture_output=True,text=True).stdout)
p='/tmp/rp/w.tcl'; open(p,'w').write(P['3478 0']); print(subprocess.run([T,'diag','--dialect','tcl8.6',p],capture_output=True,text=True).stdout)
