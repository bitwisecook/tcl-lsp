# The errors of classes, objects and definitions, with their codes.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {puts "[catch {uplevel #0 $s} m o]:$m [dict get [dict merge {-errorcode -} $o] -errorcode]"}
oo::class create A {method m {} {my bogus}; method k {} {self caller}; method kk {} {my k}; method n {} {self next}; method nn {} {my n}; method q {} {self call}}
oo::class create B {superclass A; method n {} {self next}; method q {} {next}; forward fw lindex; method kk {} {next}}
oo::class create M {superclass oo::class; self method go {} {my bogus}; method go {} {my bogus}}
A create a; B create b; M create mc
foreach s {{a m} {a zork} {a k} {a kk} {b kk} {a n} {b n} {b nn} {a q} {b q} {M go} {mc go} {oo::class create} {oo::class create X a b} {oo::class new} {A create} {A create a}
 {A create {}} {A createWithNamespace zz nn} {oo::objdefine A export createWithNamespace} {A createWithNamespace zz nn} {A createWithNamespace z2 nn} {A createWithNamespace z3} {namespace exists nn}
 {a destroy x} {A destroy x} {oo::define nosuch method x {} {}} {oo::define a method x {} {}} {oo::define} {oo::define A} {oo::objdefine nosuch} {oo::objdefine nosuch x} {oo::define A self} {oo::objdefine a self} {oo::objdefine a self x}
 {oo::define A self method s {} {return S[self]}} {A s} {oo::define A {self {method s2 {} {return S2}}}} {A s2} {oo::define A self {export varname}} {A varname x} {A varname} {A varname x y}
 {oo::define A {self {error x}}} {set ::errorInfo} {oo::define A self bogus} {oo::define A bogus}
 {oo::objdefine a {unexport destroy}} {a destroy} {a zork}
 {oo::class create N {unexport destroy}} {N create n} {n zork}
 {oo::objdefine a} {oo::define A method} {a} {A} {b unknown} {oo::define A method unknown args {next}} {b x} {self} {my} {info class call A q} {info object call b q} {info object call b fw} {info object call b nope} {info class call A nope} {info object call b destroy} {info class call B n}
 } {puts -nonewline "[string map {\n { ; }} $s] => "; t $s}
