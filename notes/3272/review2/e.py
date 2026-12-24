from b import *
P=[]
NS="namespace eval ns {variable x 1; variable a; set a(x) 1}\nset g 1\nset ga(x) 1\n"
pre=[("set a(x) 41","a(x)","a($i)"),("array set a {x 41}","a(x)","a($i)"),("array set a {}","a(x)","a($i)"),("","a(x)","a($i)"),("set j 0;set a(x) 41","a(x)","a($i)"),
("variable x; set x 41","x","::ns::$i"),("variable x","x","::ns::$i"),("variable x; set x 41","x","[namespace current]::$i"),("variable a; set a(x) 41","a(x)","::ns::a($i)"),("variable a; set a(x) 41","a(x)","a($i)"),("variable a; set a(x) 41","a(x)","::ns::${b}($i)"),
("upvar 0 ::ns::x x; set x 41","x","::ns::$i"),("upvar #0 ns::x x; set x 41","x","::ns::$i"),("namespace upvar ::ns x x; set x 41","x","::ns::$i"),("set ::ns::x 41","::ns::x","::ns::$i"),("set ::ns::x 41","::ns::x","ns::$i"),
("global g; set g 41","g","::${gg}"),("set ::g 41","::g","::$gg"),("global ga; set ga(x) 41","ga(x)","::ga($i)"),("global ga; set ga(x) 41","ga(x)","ga($i)"),("set n 41","n","${e}n"),("set n(x) 41","n(x)","${nn}($i)"),("set n(x) 41","n(x)","${nn}(x)"),("set n 41","n","$nn"),("set a(x,y) 41","a(x,y)","a($i,y)")]
mid=["set m 5","incr m","append m 1","unset m","puts [info exists m]","puts $m","catch {puts $m}","set t $m; puts $t","foreach m {1 2} {}","lassign {7 8} m","array set m {q 1}","if {[info exists m]} {set m 9}","catch {set m 5}","set z [set m 5]","proc_"]
aft=["puts $%s","puts [info exists %s]","set %s 7; puts $m","set %s 7; puts $%s","unset %s; puts [info exists m]","","set %s 7","incr %s; puts $m; set %s 1"]
import itertools
random.seed(5)
for (p,n,src),m,t in itertools.product(pre,mid,aft):
    if random.random()>.33: continue
    if m=='proc_': m='w1 m'
    T=t.replace('%s',n).replace('$::ns::x','$::ns::x')
    order=R=random.random()
    al=f"upvar 0 {src} m"
    z=random.random()
    if z<.1: al=f"puts [{al}]"
    elif z<.2: al=f"catch {{{al}}}"
    elif z<.3: al=f"if {{$i eq {{x}}}} {{{al}}}"
    elif z<.35: al=f"foreach qq 1 {{{al}}}"
    elif z<.4: al=f"{al}; upvar 0 m mm; set mm 77"
    body=f"set nn n; set gg g; set e {{}}; set b a\n{p}\n{al}\n{m}\n{T}"
    if random.random()<.2: body=f"set nn n; set gg g; set e {{}}; set b a\n{al}\n{p}\n{m}\n{T}"
    k=random.random()
    H=NS+"proc w1 {n} {upvar 1 $n z; set z w}\nproc ns::w1 {n} {upvar 1 $n z; set z w}\n"
    if k<.55: s=H+f"proc ns::p {{i}} {{\n{body}\n}}\nputs [catch {{ns::p x}} r]$r\nputs $ns::x$ns::a(x)$g$ga(x)\n"
    elif k<.8: s=H+f"proc ns::p {{}} {{\nset i x\n{body}\n}}\nputs [catch {{ns::p}} r]$r\nputs $ns::x$ns::a(x)$g$ga(x)\n"
    else: s=H+f"namespace eval ns {{\nset i x\n{body}\n}}\n"
    P.append((s,'8.6'))
print(len(P))
r=campaign(P); pickle.dump(r,open('e.pk','wb')); print(summary(r))
