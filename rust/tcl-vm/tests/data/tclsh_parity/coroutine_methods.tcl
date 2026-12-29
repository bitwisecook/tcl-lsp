# Methods and `namespace eval` run where a coroutine can suspend them (#3512, #3530).
if {[info commands coroutine] eq ""} {
    puts "no coroutines"
    exit
}
proc run {name body {more {x x x x}}} {
    set out {}
    if {[catch {coroutine c apply [list {} $body]} r]} {puts "$name: error $r"; puts [string map [list \n |] $::errorInfo]; return}
    lappend out $r
    foreach m $more {
        if {[info commands c] eq ""} break
        if {[catch {c $m} r]} {puts "$name: $out error $r"; puts [string map [list \n |] $::errorInfo]; return}
        lappend out $r
    }
    if {[info commands c] ne ""} {rename c {}}
    puts "$name: $out"
}
oo::class create B {
    method m x {return B[yield b$x][self]}
    method over {} {return [list over [yield o1] [self] [self class] [self method]]}
    destructor {catch {yield dying}; lappend ::log destroyed}
}
oo::class create C {
    superclass B
    variable v
    constructor {args} {set v $args; if {[llength $args]} {lappend v [yield made]}}
    method m x {set r [yield $x]; return m$r[next [incr x]][self]}
    method v {} {return $v}
    method viaMy {} {return my[my m 5]}
    method priv {} {yield p; return [self object]}
    method fail {} {yield before; error boom}
    method tail {} {yield t; tailcall my v}
    method deep n {if {$n == 0} {return [yield bottom]}; return [my deep [expr {$n - 1}]]}
    method br {} {yield b; return -code break}
    unexport priv
    method usePriv {} {my priv}
}
set log {}
C create o
run method {o m 1}
run my {o viaMy}
run next {o over}
run private {o usePriv}
run fail {o fail}
run tail {o tail}
run deep {o deep 30} {z}
run break {foreach a {1 2} {o br}; return done$a}
run ctor {C create p 1 2; p v}
run new {set q [C new 3]; set r [$q v]; $q destroy; return $r}
run ctorfail {oo::class create D {constructor {} {yield 1; error bad}}; catch {D create d} m; list $m [info commands d]}
puts [info commands ::d]
puts $log
oo::objdefine o method own {} {return own[yield 1][self]}
run objdefine {o own}
oo::objdefine o forward fw my own
run forward {o fw}
proc target args {yield t; error "t: $args"}
oo::objdefine o forward fp target a b
run forwardproc {o fp c}
oo::class create F {
    filter flt
    method flt args {set a [yield f]; list $a [next {*}$args] [self target]}
    method x {} {yield x}
}
F create ff
run filter {ff x}
puts [catch {ff x} m],$m
run filter2 {ff x}
run destroy {C create z; z destroy; return $::log}
# context after a suspension
C create k
coroutine c1 apply {{} {k m 1}}
puts [catch {self} m],$m
puts [catch {k over} m],$m
puts [c1 z][c1 y]
proc lvl {} {info level}
oo::objdefine k method lv {} {yield [lvl]; list [lvl] [info level 0] [uplevel 1 {info level}]}
run level {k lv}
namespace eval q {variable x 0; proc in {} {return in}}
run nseval {namespace eval ::q {yield 6; set x 1; in}}
run nsevalvar {namespace eval ::q {variable x; yield [namespace current]; list $x [namespace current] [info level]}}
run inscope {namespace inscope ::q {yield 7; set x 2}}
run nsfail {namespace eval ::q {
    yield 1
    error inside
}}
run nsbreak {foreach a {1 2} {namespace eval ::q {yield 1; break}}; return $a}
run nsreturn {namespace eval ::q {yield 1; return early}; return late}
run myeval {o eval {}}
proc rec n {namespace eval ::q [list rec2 $n]}
proc rec2 n {if {$n == 0} {return bottom}; rec [expr {$n - 1}]}
puts [rec 100]
