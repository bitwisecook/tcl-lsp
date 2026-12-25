# TclOO: filters, next, nextto and overridden built-ins.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    return
}

puts "-- filter declarations and the filtered method"
interp create part0
part0 eval {
oo::class create Base { method tr args {puts "[self filter] / [self target]"; next {*}$args}; method m {} {puts m} }
oo::class create Sub { superclass Base; filter tr }
Sub create s
s m
Base create b
oo::objdefine b filter tr
b m
oo::class create Mix { method tr args {puts "mix [self filter] / [self target]"; next {*}$args}}
oo::objdefine s mixin Mix
s m
oo::objdefine s filter tr
s m
oo::objdefine s method m {} {puts om; next}
s m
}
interp delete part0

puts "-- next and nextto usage, lookup and error codes"
interp create part1
part1 eval {
proc t s { puts "[catch {uplevel 1 $s} m o]:$m [expr {[dict exists $o -errorcode]?[dict get $o -errorcode]:{}}]" }
oo::class create A { method m {x} {return A$x}; constructor {p} {set x 1}; method f {x} {return $x} }
oo::class create B { superclass A; constructor {p} {nextto A}
 method m {args} {nextto A {*}$args}; method n {args} {nextto B}
 method f args {next {*}$args}
 forward g my m; forward h list 1 2
 forward ff my f }
oo::class create C { superclass B; constructor {} {nextto A 1}
 method m args {next {*}$args}; method g args {next {*}$args}; method ff args {next {*}$args}; method h args {next {*}$args}}
t {B create b 1}
C create c
t {c m}
t {c m 1 2}
t {c g}
t {c ff}
t {c h 3}
t {c n}
t {c f 1 2 3}
oo::define C method m {} {nextto nosuch}
t {c m}
oo::define C method m {} {nextto C}
t {c m}
oo::define B method m {} {nextto C}
oo::define C method m {} {next}
t {c m}
oo::define C constructor {} {nextto C}
t {C new}
oo::define C destructor {nextto C}
t {c destroy}
oo::define B constructor {} {nextto C}
oo::define C constructor {} {next}
t {C new}
oo::define A constructor {} {}
oo::define B constructor {} {}
oo::define C constructor {} {}
oo::define C destructor {}
catch {c destroy}
C create c
oo::define C method m {} {nextto}
t {c m}
oo::define C method m {} {nextto c}
t {c m}
oo::define C method m {} {my k}; oo::define C method k {} {next}
t {c m}
oo::objdefine c {method k {} {nextto C}; method z {x y} {}; method y args {my z {*}$args}; export k}
t {c k}
t {c k 1}
t {c y 1}
t {nextto C}
t {next}
t {self filter}
t {self}
oo::define C method m {} {self bogus}
t {c m}
}
interp delete part1

puts "-- overridden factories and destroy"
interp create part2
part2 eval {
proc t s { puts "[catch {uplevel 1 $s} m]:$m" }
oo::class create M { superclass oo::class; method create args {next {*}$args}; method new args {next {*}$args} }
M create K {constructor {p} {set x 1}; method destroy args {next {*}$args}}
t {K create}
t {K create a}
t {K new}
t {K new 1 2}
K create k 1
t {k destroy 1}
t {k destroy}
t {K new 1 2}
t {K destroy 1}
oo::class create Z
t {Z destroy 1}
Z create z
t {z destroy 1 2}
t {Z create}
t {Z createWithNamespace a}
}
interp delete part2

puts "-- the frame next runs in"
interp create part3
part3 eval {
proc t s { puts "[catch {uplevel 1 $s} m]:$m" }
oo::class create A {method m {} {uplevel 1 {set x}}; method l {} {info level}; method i {} {info level 0}; method b {} {puts body; variable v; upvar 1 x y; set y}}
oo::class create B {superclass A; method m {} {set x inner; next}; method l {} {list [info level] [next]}; method i {} {next}; method b {} {set x inner2; next}}
B create b
proc p {} { set x outer; list [catch {b m} r] $r [b l] [b i] [catch {b b} r] $r }
t p
oo::class create M { superclass oo::class; method create args {set r [next {*}$args]; list $r}; method new args {next {*}$args} }
M create K {constructor {p} {set x 1; uplevel 1 {set zz 5}}}
namespace eval n { ::K create k 1; puts [info commands k][info commands ::n::*] }
proc q {} { ::K create ::kk 1; info exists zz }
t q
namespace eval n { ::M create KK {method m {} {return [namespace current]}}; puts [info commands ::n::*]; KK create w}
puts [info commands ::n::w]
oo::class create S {superclass oo::class; method mk args {my create {*}$args}}
namespace eval n { ::S create S1; S1 mk o1}
puts [lsort [info commands ::n::*]]
}
interp delete part3

puts "-- completions through next"
interp create part4
part4 eval {
oo::class create E {method m {} {error boom}; method q {} {upvar 1 v v; unset v}; method r {} {return -level 2 zip}; method br {} {return -code break}}
oo::class create F {superclass E; method m {} {next}; method q {} {next}; method r {} {next; puts no}; method br {} {while 1 {next}; puts broke}}
F create f
proc p {} {set v out; f q; lappend r [info exists v]}
puts [p]
proc s {} {f r; puts here}
puts [s]
puts [catch {f br} m]$m
proc p {} {f m}
catch p m o; puts $::errorInfo; puts [dict get $o -errorstack]
}
interp delete part4
