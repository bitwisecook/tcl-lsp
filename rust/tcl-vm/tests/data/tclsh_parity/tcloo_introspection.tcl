# `info object` and `info class` on classes, objects and neither.
if {[info commands ::oo::class] eq {}} {puts none; exit}
proc t s {puts "$s: [catch {uplevel #0 $s} m]:$m [expr {$m ne {} && [catch {uplevel #0 $s}] ? $::errorCode : {}}]"}
oo::class create A {constructor {a {b 2} args} {set x 1}; destructor {puts -nonewline {}}; method m1 {a {b {c d}}} { return 1 }; forward f1 string range abc; method Priv {} {}; variable v1 v2; filter flt; method flt args {next {*}$args}; export Priv; unexport m1}
oo::class create B {superclass A; mixin A; method m2 {} {}; self method cm {} {}}
A create a 1; B create b 1
oo::objdefine a {method om {x} {foo $x}; forward of lindex {a b}; variable ov; mixin B; filter om; unexport om}
foreach c {A B nosuch a} {
 foreach sub {constructor destructor filters mixins superclasses subclasses variables instances} {t "info class $sub $c"}
 foreach sub {definition methodtype forward call} {foreach m {m1 f1 nosuch} {t "info class $sub $c $m"}}
 t "lsort \[info class methods $c]"; t "lsort \[info class methods $c -private]"
 t "lsort \[info class methods $c -all]"; t "lsort \[info class methods $c -all -private]"
}
foreach o {a b A nosuch} {
 foreach sub {class filters variables vars} {t "info object $sub $o"}
 if {$o ne "A"} {t "info object mixins $o"}
 t "lsort \[info object methods $o]"
 t "lsort \[info object methods $o -private]"; t "lsort \[info object methods $o -all]"; t "lsort \[info object methods $o -all -private]"
 foreach m {om of nosuch} {foreach sub {definition forward methodtype call} {t "info object $sub $o $m"}}
 foreach k {object class metaclass mixin typeof x} {if {$k in {mixin typeof}} {foreach c {A B nosuch} {t "info object isa $k $o $c"}} else {t "info object isa $k $o"}}
 foreach c {A B nosuch a oo::object} {t "info object class $o $c"}
}
foreach s {{info object} {info class} {info object foo} {info class foo a} {info object isa} {info object isa object} {info object class} {info object methods} {info object methods a -foo} {info object methods a -all -foo} {info class methods A -foo} {info class instances} {info class instances A a b c} {info class instances A ::a} {info class instances A *b} {info class call A} {info object call a} {info object call a m x} {info object namespace a x} {info object vars a x y z} {info object variables a -foo} {info class variables A -private} {info class variables A x y} {info class superclasses} {info class superclasses A x} {info class definition A} {info class constructor A x} {info object definition a} {info object forward a} {info object methodtype a} {info class methodtype A} {info class forward A} {info class subclasses A *B} {info class subclasses A x y} {info object creationid} {info class properties A} {info object properties a}} {t $s}
foreach s {{a} {a nosuch} {a m1} {a Nosuch} {b nosuch} {a om} {A} {A nosuch} {A cm} {B cm} {A create} {A create x} {A create {} 1} {A new} {oo::class} {oo::class new} {oo::object foo} {oo::object create a} {a f1} {a f1 1} {a f1 1 2} {self} {next} {nextto A} {my} {A destroy x}} {t $s}
foreach c {oo::object oo::class} {foreach sub {constructor destructor superclasses} {t "info class $sub $c"}}
