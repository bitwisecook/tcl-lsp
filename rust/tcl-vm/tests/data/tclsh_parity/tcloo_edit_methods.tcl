# `deletemethod`, `renamemethod`, and commands that go with their object.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m o]; puts "$c|$m|[expr {$c?[dict get $o -errorcode]:{}}]"}
oo::class create A {method a {} {return a}; method b {} {return b}; method c {} {return c}; export zz; unexport b}
A create o
t {oo::define A deletemethod nope}
t {oo::define A renamemethod a a}
t {oo::define A renamemethod a b}
t {oo::define A renamemethod a zz}
t {oo::define A renamemethod nope nope}
t {oo::define A renamemethod b d}
t {o d}
t {lsort [info class methods A]}
t {lsort [info class methods A -private]}
t {oo::define A deletemethod zz a nope c}
t {o a}
t {o c}
t {oo::objdefine o deletemethod c}
t {oo::objdefine o {method c {} {return oc}}}
t {o c}
t {oo::objdefine o {renamemethod c e}}
t {o e}
t {o c}
t {oo::objdefine o {deletemethod e}}
t {o e}
t {info object methods o}
oo::class create P {destructor {puts "d [info commands o2]"; rename [self] {}; puts "after [catch {self} m] $m [catch {my destroy} m] $m [catch {next} m] $m [namespace current] [namespace exists [namespace current]]"}}
P create o2
rename [info object namespace o2]::my ::mm
t {o2 destroy}
t {info commands mm}
oo::class create Q {destructor {puts x; error in-q}}
Q create o4
interp bgerror {} bge; proc bge {m o} {puts "bg $m"}
t {o4 destroy}
t {info commands o4}
Q create o5; rename o5 {}; update
