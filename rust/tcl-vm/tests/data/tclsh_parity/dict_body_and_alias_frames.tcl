# #3519: `yield` and `tailcall` in the body of a `dict` command, an ensemble's member
# and an alias's target; the errors, codes and namespaces those bodies give.
if {[catch {package require Tcl 8.6}]} {
    puts "no coroutines"
} else {
    interp alias {} pause {} yield
    interp alias {} pause2 {} pause
    interp alias {} ev {} eval
    interp alias {} al {} dict for {k v} {a 1}
    namespace eval e {
        proc y x {yield $x; return got$x}
        proc t x {tailcall list $x}
        namespace export *
        namespace ensemble create -map {y y t t ev ::eval w {::dict with}}
    }
    proc steps {body} {
        set n 0
        if {[catch {coroutine c apply [list {} $body]} m]} {return "first: $m"}
        set out [list $m]
        while {[llength [info commands c]] && [incr n] < 9} {
            if {[catch {c r$n} m]} {lappend out "E:$m"} else {lappend out $m}
        }
        return $out
    }
    foreach b {
        {dict for {k v} {a 1 b 2 c 3} {if {$v} {yield $k$v}}; return done}
        {dict for {k v} {a 1 b 2 c 3} {if {$v==2} break; yield $v}; return done}
        {dict for {k v} {a 1 b 2 c 3} {if {$v==2} continue; yield $v}; return done}
        {set r [dict for {k v} {a 1} {if 1 {yield $k}}]; return <$r>}
        {set r [dict map {k v} {a 1 b 2} {if 1 {yield $k}}]; return <$r>}
        {dict map {k v} {a 1 b 2 c 3} {if {$v==2} continue; if {$v==3} {set k z}; yield $k}}
        {dict map {k v} {a 1 b 2} {if {$v==2} break; yield $k}}
        {dict filter {a 1 b 2 c 3} script {k v} {if 1 {string equal [yield $k] r2}}}
        {dict filter {a 1 b 2} script {k v} {if 1 {yield $k}}}
        {set d {k 1 j 2}; dict with d {if 1 {set k [yield $k]}}; return $d}
        {set d {k 1 j 2}; dict with d {if 1 {set k 5; yield x; unset j}; list $k}; return $d}
        {set d {x {k 1}}; dict with d x {set k [yield $k]}; return $d}
        {set d {k 1}; dict update d k v {if 1 {set v [yield $v]}}; return $d}
        {set d {k 1}; set c [catch {dict update d k v {if 1 {set v [yield $v]; error boo}}} m]; return $c$m$d}
        {set d {k 1}; set c [catch {dict with d {if 1 {set k [yield $k]; error boo}}} m]; return $c$m$d}
        {set d {k 1}; foreach i {1 2} {dict with d {if {$i==1} {yield $i; continue}; yield b}}; return $d}
        {dict for {k v} {a 1} {dict for {x y} {b 2 c 3} {if 1 {yield $k$x}}}; return z}
        {dict for {k v} {a 1} {if 1 {return R$k}}; return z}
        {catch {dict for {k v} {a 1 b} {yield $k}} m; return $m}
        {catch {dict for {k v} {a 1} {if 1 {yield 1; error e}}} m; return $m|$::errorInfo}
        {set d {k 1}; catch {dict with d {if 1 {yield 1; error e}}} m; return $m|$::errorInfo}
        {set d {k 1}; catch {dict update d k v {if 1 {yield 1; error e}}} m; return $m|$::errorInfo}
        {catch {dict map {k v} {a 1} {if 1 {yield 1; error e}}} m; return $m|$::errorInfo}
        {catch {dict filter {a 1} script {k v} {if 1 {yield 1; error e}}} m; return $m|$::errorInfo}
        {set c {dict for}; {*}$c {k v} {a 1} {if 1 {yield $k}}; return z}
        {eval {dict for {k v} {a 1} {if 1 {yield $k}}}; return z}
        {pause a; return done}
        {set x [pause a]; return $x}
        {ev {yield q; yield r}; return z}
        {pause2 b; return done}
        {al {if 1 {yield e}}; return z}
        {e y 2; set z [e y 3]; return $z}
        {e ev {yield 4}; return z}
        {set d {k 1}; e w d {set k [yield $k]}; return $d}
        {e t 5; return z}
        {set c [list e y]; {*}$c 6; return z}
    } {puts [list $b [steps $b]]}
    proc t1 {} {dict for {k v} {a 1} {tailcall list a}}
    proc t2 {} {set d {k 1}; dict with d {tailcall list b $k}}
    proc t3 {} {set d {k 1}; dict update d k v {if 1 {tailcall list c $v}}}
    proc t4 {} {dict map {k v} {a 1} {if 1 {tailcall list d}}}
    proc t5 {} {dict filter {a 1} script {k v} {if 1 {tailcall list e}}}
    proc t6 {} {dict for {k v} {a 1 b 2} {if 1 {tailcall list $k $v}}; return no}
    proc t7 {} {set r [dict for {k v} {a 1} {if 1 {tailcall list f}}]; return no}
    proc t8 {} {interp alias {} tc {} tailcall list; tc g; return no}
    foreach p {t1 t2 t3 t4 t5 t6 t7 t8} {puts "$p [catch $p m]:$m"}
}
interp alias {} se {} set
interp alias {} st {} set x
interp alias {} er {} error boo
interp alias {} nc {} namespace current
interp alias {} up {} uplevel 1
interp alias {} br {} break
interp alias {} av {} pr a
interp alias {} av2 {} av
interp alias {} gone {} nosuch x
interp alias {} pro {} proc
proc pr {a b} {list $a $b [uplevel 1 {namespace current}] [info level 0]}
proc tgt args {list $args [namespace current]}
namespace eval N {proc tgt args {return wrong}}
set dict dict
foreach b {
    {$dict for {k v} {a 1 b 2} {if {$v == 2} {error boo}}}
    {$dict for {k v} {a 1 b 2} {set z 1; set x [list $k $v}; set z}
    {$dict for {k v} {a 1 b 2} {return $k}; set z 1}
    {$dict for {k v} {a 1 b 2} {return -code break $k}}
    {set d {k 1 j 2}; $dict with d {set k 5; error boo}}
    {set d {k 1 j 2}; catch {$dict with d {set k 5; error boo}}; set d}
    {set d {k 1 j 2}; $dict with d {set d x}}
    {set d {k 1}; $dict with d {set d x; error boo}}
    {set d {k 1}; foreach i {1 2} {$dict with d {incr k; continue}}; set d}
    {set d {k 1}; $dict update d k v {incr v; error boo}}
    {set d {k 1}; $dict update d k v {unset v}; set d}
    {set d {k 1}; dict with d {
        if 1 {error boo}}}
    {set d {k 1}; dict update d k v {if 1 {error boo}}}
    {se loc 5; set loc}
    {nc}
    {er}
    {ev {er}}
    {av c}
    {av2 c}
    {av}
    {av2}
    {av b c}
    {up {set loc 7}; set loc}
    {while 1 br; list out}
    {gone}
    {pro foo {} {namespace current}; list [foo] [info commands foo]}
    {interp alias {} t {} tgt 1; t 2}
    {interp alias {} t {} N::tgt 1; t 2}
} {
    foreach ns {:: ::N} {
        proc ${ns}::p {} "global dict\n$b"
        set c [catch {${ns}::p} m]
        puts [list $ns $b $c $m [expr {$c == 1 ? $::errorInfo : {}}]]
    }
}
if {![catch {package require Tcl 8.6}]} {
    foreach b {
        {$dict map {k v} {a 1 b 2} {append k x; incr v}}
        {$dict map {k v} {a 1 b 2} {unset k; set v}}
        {$dict map {k v} {a 1 b 2 c 3} {if {$v == 2} break; set v}}
        {dict map {k v} {a 1 b 2 c 3} {if {$v == 2} break; set v}}
        {dict filter {a 1} script {k v} {error boo}}
    } {
        proc p {} "global dict\n$b"
        set c [catch p m]
        puts [list $b $c $m [expr {$c == 1 ? $::errorInfo : {}}]]
    }
}
proc note args {puts "trace $args"}
trace add execution tgt {enter leave} note
interp alias {} t {} tgt 1
t 2
trace add execution t {enter leave} note
t 4
puts end
