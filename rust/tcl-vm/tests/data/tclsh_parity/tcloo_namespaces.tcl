# Objects made in namespaces, and `self` outside a method.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s => $c:$m [expr {$c==1 ? $::errorCode : {}}]"}
oo::class create A {method f args {next {*}$args}; method m {} {return [self call]}; filter f}
t {info class call A m}; A create a; t {a m}; t {info object call a m}
t {info class call A f}; t {info class call A destroy}; t {info object call a f}
t {oo::object create puts}; t {oo::object create p1}; proc pp {} {}; t {oo::object create pp}
t {namespace eval foo {oo::object create puts}}; t {foo::puts destroy}
t {namespace eval foo {oo::class create Q {method x {} {self namespace}}}}; t {foo::Q create nope::b}; t {[foo::Q create b] x}
t {self}; t {next}; t {my x}
t {oo::objdefine a {method k {} {proc ::zz {} {self}; zz}}}; t {a k}
t {oo::objdefine a {method k2 {} {eval {self}}; method k3 {} {namespace eval ::foo {self}}; method k4 {} {uplevel 1 {self}}}}; t {a k2}; t {a k3}; t {a k4}
t {info object vars a}
