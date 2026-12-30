# #3622: the operations of the definition slots.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
proc t {n s} {puts "$n [catch {uplevel #0 $s} m]:$m"}
oo::class create Meta {superclass oo::class; constructor {a args} {puts "meta $a $args"; next {method hi {} {return hi}}}; method extra {} {return ex}}
t 1 {Meta create M1 5 6; [M1 new] hi}
t 2 {M1 extra}
oo::class create A {method m {} {return m}}
oo::class create B {method b {} {return b}}
oo::class create C
t 3 {oo::define C superclass -append A; info class superclasses C}
t 4 {oo::define C superclass -set A B; info class superclasses C}
t 5 {oo::define C mixin -append A; info class mixins C}
t 6 {oo::define C variable -append x y; info class variables C}
t 7 {oo::define C variable z; info class variables C}
t 8 {oo::define C variable -set q; info class variables C}
t 9 {oo::define C variable -clear; info class variables C}
t 10 {A create a; oo::objdefine a class B; list [info object class a] [a b]}
t 11 {oo::define A definitionnamespace -instance ::oo::objdefine}
t 12 {info class definitionnamespace A}
t 13 {oo::objdefine a mixin -append B; info object mixins a}
t 14 {oo::objdefine a variable -append x; info object variables a}
t 15 {oo::objdefine a filter foo; info object filters a}
t 16 {oo::copy a aa; aa b}
t 17 {oo::define C superclass -remove A; info class superclasses C}
t 18 {oo::define C superclass -clear; info class superclasses C}
t 19 {oo::define C filter -prepend k; info class filters C}
t 20 {oo::define C filter -bogus k}
t 21 {oo::define C filter; info class filters C}
t 22 {oo::define C superclass C}
t 23 {oo::define C superclass nope}
t 24 {oo::define C mixin nope}
t 25 {oo::define C mixin A A}
t 26 {oo::define C superclass A A}
t 27 {oo::define C variable a(1)}
t 28 {oo::objdefine a class}
t 29 {oo::objdefine C class A}
t 30 {oo::objdefine oo::object class A}
t 31 {oo::define C {superclass}; info class superclasses C}
t 32 {oo::define C {variable a a b}; info class variables C}
t 33 {oo::define C mixin; info class mixins C}
t 34 {oo::define::superclass}
t 35 {oo::define C {superclass -bogus A}}
t 36 {oo::define C {self mixin A}; info object mixins C}
t 37 {oo::class create D {superclass C; self method s {} {return s}}; D s}
t 38 {D createWithNamespace d ::dns; info object namespace d}
t 39 {oo::class createWithNamespace DD ::ddns}
t 40 {oo::define D {self {method z {} {self}}}; D z}
t 41 {oo::define D {unexport destroy}; D create dd; dd destroy}
