# #3622: what oo::copy takes to the copy, and what runs on it.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
proc t {n s} {puts "$n [catch {uplevel #0 $s} m o]:$m [expr {[dict get $o -code]==1?[dict get $o -errorcode]:""}]"}
oo::class create M {method q {} {return q}}
oo::object create o; oo::objdefine o mixin M
oo::class create MC {mixin M}
t 1 {M destroy; list [info object isa object o] [info object isa object MC]}
oo::class create A {
  variable v
  constructor {} {set v 5; my variable arr; set arr(a) 1; set arr(b) 2; namespace eval [namespace current] {proc hello x {list [namespace current] $x}; variable w 9}}
  method get {} {my variable arr w; list $v [lsort -stride 2 [array get arr]] $w}
  method hi {} {hello 3}
  method set x {set v $x}
}
A create a
t 2 {set b [oo::copy a b]; b set 77; list $b [a get] [b get] [lindex [b hi] 1] [expr {[lindex [b hi] 0] eq [info object namespace b]}]}
t 3 {oo::copy a b}
t 4 {oo::copy a c ::cns; info object namespace c}
t 5 {oo::copy a c2 ::cns}
t 6 {oo::copy}
t 7 {oo::copy nope}
t 8 {oo::copy oo::class}
t 9 {oo::copy oo::object obj2; info class superclasses obj2}
t 10 {info class methods obj2}
t 11 {oo::objdefine a {method pq {} {return pq}; filter flt; variable z; export eval}; oo::copy a d; list [info object methods d] [info object filters d] [info object variables d]}
oo::class create B {superclass A; method <cloned> src {next $src; set ::log [list [self] $src]}; method eb {} {return eb}; destructor {lappend ::log dd}; filter ff; method ff args {next {*}$args}}
t 12 {B create e; oo::copy e f; set log}
t 13 {oo::copy B B2; list [info class superclasses B2] [info class filters B2] [lsort [info class methods B2 -private]] [info class destructor B2]}
t 14 {[B2 new] eb}
oo::class create E {method <cloned> src {error boo}}
t 15 {E create x; oo::copy x y}
puts $errorInfo
t 16 {info object isa object y}
oo::class create E2 {method <cloned> {a b} {}}
t 17 {E2 create x2; oo::copy x2 y2}
t 18 {namespace eval nn {oo::copy ::a zz}; info object isa object ::nn::zz}
t 19 {set n [oo::copy a {}]; string match ::oo::Obj* $n}
t 20 {oo::class create S2 {superclass A; variable v; method two {} {incr v}}; S2 create s; list [s two] [[oo::copy s] two]}
t 21 {a destroy; b get}
t 22 {oo::objdefine b method <cloned> args {return hh}; oo::copy b bb; lindex [bb get] 0}
t 30 {namespace eval ::taken {}; oo::copy b b ::taken}
t 31 {oo::copy b b ::nottaken}
t 32 {namespace exists ::nottaken}
