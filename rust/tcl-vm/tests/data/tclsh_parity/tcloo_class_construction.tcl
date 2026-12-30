# #3622: the constructor of oo::class, under a metaclass and when it fails.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
proc t {n s} {puts "$n [catch {uplevel #0 $s} m o]:$m [expr {[dict get $o -code]==1?[dict get $o -errorcode]:""}]"}
oo::class create M {superclass oo::class; constructor {s} {next {}; next $s}; destructor {puts dtor-M}}
t 1 {M create C {method a {} {return a}}}
t 2 {[C new] a}
t 3 {C destroy}
t 4 {oo::define oo::object}
oo::class create A
t 5 {oo::define A {superclass -clear x}}
puts $errorInfo
t 7 {oo::class create D {error foo}}
puts $errorInfo
t 8 {info commands ::D}
t 9 {oo::class create D {method a {} {error x}}; [D new] a}
puts $errorInfo
t 10 {oo::class create E {constructor {} {error c}}; E new}
puts $errorInfo
t 11 {oo::class create F {constructor {} {[self] destroy}}; F new}
t 12 {oo::class create ::q::r::G; info class methods ::q::r::G}
t 13 {oo::objdefine A {bogus}}
t 14 {oo::define A bogus 1}
t 15 {oo::define A -x}
t 16 {oo::define A mixin}
t 17 {oo::define A mixin A2}
t 19 {info object class D}
t 20 {oo::define nosuch x}
t 21 {A create}
t 22 {A create y; y}
t 23 {y nosuch}
puts $errorInfo
t 24 {oo::object create z; z nosuch}
t 25 {oo::objdefine y {unexport destroy}; y foo}
t 26 {rename A {}; info commands y}
t 27 {oo::class create P; oo::class create Q {superclass P}; oo::class create R {superclass Q}; P destroy; info commands {[QR]}}
t 28 {oo::class create P {self {method k {} {return k}}}; P k}
t 29 {oo::class create T {self mixin P}; info object mixins T}
