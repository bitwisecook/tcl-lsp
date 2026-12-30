# `self` and `info ... call` in constructors, destructors, filters and copies.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {puts "[catch {uplevel #0 $s} m o]:$m [dict get [dict merge {-errorcode -} $o] -errorcode]"}
oo::class create A {method m x {self $x}; method f args {next {*}$args}; constructor {} {set ::r [list [self method] [self call] [self next] [catch {self caller} m] $m]}; destructor {set ::r [list [self method] [self call] [self next]]}}
oo::class create B {superclass A; constructor {} {next}; destructor {next}; method c {} {A new; set ::r}; method w {} {A create ::zw; ::zw destroy; set ::r}}
A create a; B create b
foreach s {{set r} {a m cl} {a m c} {a m filter} {a m target} {a m class} {a m me} {a m next} {a m ob} {a m {}} {b c} {b w} {b destroy} {set r}
 {oo::objdefine a method o {} {list [self call] [catch {self class} m o] $m [dict get $o -errorcode] [self method]}} {a o}
 {oo::objdefine a {method m x {next $x}}} {a m next} {a m call}
 {oo::copy a c} {c m call} {oo::objdefine a forward l list} {a l 1} {info object call a l}
 {info object methods A -all} {info object methods a -all -private} {info class methods A -all -private} {info object call a} {info object call} {info class call A} {info object call a m x} {A new x} {A create q x}
 } {puts -nonewline "[string map {\n { ; }} $s] => "; t $s}
