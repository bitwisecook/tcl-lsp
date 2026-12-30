# `oo::configurable`, its support class and `oo::abstract`.
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s => $c:$m [expr {$c==1 ? $::errorCode : {}}]"}
if {[package vcompare [package present Tcl] 9] < 0} {puts "no oo::configurable"; exit}
oo::configurable create P {property a b; variable a b; constructor {} {set a 1; set b 2}; method priv args {my configure {*}$args}}
P create p
t {p configure}; t {p configure -a}; t {p configure -a 3 -b 4}; t {p configure}; t {p configure -a 1 -b}; t {p priv -a 1 -b}; t {p configure -c}; t {p nope}
t {info class mixins P}; t {info object class P}; t {info class superclasses P}; t {info object call p configure}; t {info object methods p -all}; t {info class methods P -all}
t {info object methodtype p configure}; t {info class methodtype oo::configuresupport::configurable configure}; t {info class definition oo::configuresupport::configurable configure}
t {info class definitionnamespace oo::configurable}; t {info class definitionnamespace oo::configuresupport::configurable -instance}; t {info class definitionnamespace oo::configurable -instance}; t {info class definitionnamespace P}
oo::class create Q {superclass P; method configure args {return [list q {*}[next {*}$args]]}}
Q create q; t {q configure}; t {q configure -a}; t {info object call q configure}; t {info class call Q configure}
t {oo::define Q {property z -get {return zz}}}; t {oo::define P {property z -get {return zz}}}; t {q configure -z}; t {oo::objdefine q {property y -get {return yy}}}; t {q configure}
oo::class create R {}; R create r; t {oo::objdefine r {property y}}; t {r configure}; t {oo::configuresupport::objreadableproperties}
t {oo::define P {mixin}}; t {p configure}; t {info class mixins P}; t {oo::define P {property w}}
oo::class create M {mixin oo::configuresupport::configurable}; M create m; t {m configure}; t {oo::define M {property x}}; t {oo::objdefine m {property x}}; t {m configure -x 1}; t {m configure}
oo::copy P P2; t {info class mixins P2}; t {P2 create p2}; t {oo::define P2 {property k}}
oo::objdefine p {method o {} {self call}; filter f; method f args {list f [next {*}$args]}}; t {p o}; t {p configure}; 
t {oo::configurable new}; t {oo::configurable create}; t {oo::configurable create X a b}; t {info commands X}; t {oo::configurable create X {property x}}; t {info class constructor oo::configurable}
oo::class create MC {superclass oo::configurable}; t {MC create N {property n}}; t {N create n}; t {n configure -n 5}; t {n configure}
t {oo::abstract create A {method m {} {return m}}}; t {A new}; t {A create a}; t {A createWithNamespace a b}; t {A nope}; t {oo::class create B {superclass A}}; t {[B new] m}; t {info object class A}; t {info class instances oo::abstract}; t {oo::abstract new {}}; t {oo::define A self method mk {} {my new}}; t {[A mk] m}
t {oo::define A self export new}; t {[A new] m}; t {info object methods A -all}; t {oo::abstract destroy}; t {info commands ::A}
rename oo::configurable oo::cc; t {info class instances oo::class}
t {oo::configuresupport::configurable destroy}; t {n configure}; t {info class mixins N}
