# The built-in methods, `unknown`, and the order of an object's destruction.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s => $c:$m [expr {$c==1 ? $::errorCode : {}}]"}
oo::class create A {method m x {}; method Priv {} {return P}; method pub {} {[self] Priv}; method pubm {} {my Priv}; method c {} {self call}}
A create a
t {a pub}; t {a pubm}
foreach m {eval variable Priv create destroy unknown <cloned> pub} {t "info object call a $m"; t "info class call A $m"; t "info object call A $m"}
t {info class methods oo::object}; t {lsort [info class methods oo::object -private]}; t {info class methods oo::class}; t {lrange [lsort [info class methods oo::class -private]] end-2 end}
t {lsort [info class methods oo::class -all]}; t {lsort [info class methods oo::class -all -private]};t {lsort [info object methods oo::class -all]}; t {lsort [info object methods oo::class -all -private]}
t {info object methods oo::class -private}
t {info class methodtype oo::object eval}; t {info class definition oo::object eval}; t {info class forward oo::object eval}
oo::define A {export eval; unexport c}
t {a eval {self method}}; t {a c}; t {lsort [info class methods A]}; t {lsort [info class methods A -all]}
oo::class create B {superclass A; method c {} {next}; unexport eval}
B create b
t {b c}; t {b eval {}}; t {b zork}; oo::objdefine b export eval; t {b eval {}}; t {b zork}; t {lsort [info object methods b]}; t {lsort [info object methods b -all]}
oo::class create M {superclass oo::class; destructor {puts "dtor [self] [info object isa object x]"}}
M create X {destructor {puts "X inst dtor inst"}}; X create x; t {X destroy}
M create X {destructor {puts "X inst dtor inst"}}; X create x; rename X {}; t {x foo}
M create X; t {M create Y a b}; t {M new a b}; t {oo::class new}; t {oo::class createWithNamespace Z zz}; t {oo::define oo::class {self export createWithNamespace}};
t {oo::class createWithNamespace Z zz}; t {info object namespace Z}
t {oo::class createWithNamespace Z}
oo::class create D {constructor {a b} {}; destructor {return -code break}}
t {D new}; t {D create d}; t {D create d 1 2 3}; t {D create d 1 2}; t {d destroy}
t {oo::object create oo x y}; t {oo::object new 1 2}
