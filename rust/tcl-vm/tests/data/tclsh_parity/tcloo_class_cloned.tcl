# The `<cloned>` of a class that has class methods.
if {[package vcompare [package present Tcl] 9] < 0} {puts "no classmethod"; exit}
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s => $c:$m [expr {$c==1 ? $::errorCode : {}}]"}
oo::class create A {classmethod cm {} {return cm[self]}; method m {} {return m}; initialise {variable v 5}}
t {oo::copy A B}; t {B cm}; t {[B new] cm}; t {info object call A <cloned>}; t {info object mixins B}; t {info class superclasses B}; t {info object call B cm}
t {oo::define B classmethod cm {} {return new}}; t {B cm}; t {A cm}
oo::class create S {superclass A}; t {S cm}; t {oo::copy S S2}; t {S2 cm}; t {info object mixins S2}
oo::class create MC {superclass oo::class; method <cloned> {args} {puts "<$args> [self]"; next {*}$args}}
MC create X {classmethod q {} {return q}}; t {oo::copy X Y}; t {Y q}
oo::class create MD {superclass oo::class; method <cloned> {args} {}}
MD create X2 {classmethod q {} {return q}}; t {oo::copy X2 Y2}; t {Y2 q}
t {oo::objdefine A export <cloned>}; t {A <cloned>}; t {A <cloned> a b}; t {A <cloned> nope}
t {info object methods A -all -private}; t {info class call oo::class <cloned>}
