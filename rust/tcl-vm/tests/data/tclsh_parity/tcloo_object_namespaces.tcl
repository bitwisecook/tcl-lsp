# An object and its namespace go together, whichever is deleted.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s => $c:$m [expr {$c==1 ? $::errorCode : {}}]"}
oo::class create A {variable v; constructor {} {set v 1; my variable u; set u 2; variable z}; method ns {} {namespace current}; destructor {puts "bye [namespace current]"}}
A create a; set n [a ns]
t {info object vars a}; t {info object vars a v*}; t {lsort [info vars ${n}::*]}; t {namespace exists $n}; t {lsort [info commands ${n}::my]}
trace add variable ${n}::v unset {puts unset;#}
t {a destroy}; t {namespace exists $n}; t {info exists ${n}::v}
A create a; set n [a ns]; t {namespace delete $n}; t {info commands a}
A create a; set n [a ns]; t {${n}::my ns}; t {rename a {}}; t {namespace exists $n}
A create a; namespace eval q {A create b}; t {namespace delete q}; t {A create a}; t {A destroy}; t {info commands a}
oo::object create o; t {info object vars o}; t {namespace eval [info object namespace o] {variable j; variable l 2}}; t {info object vars o}; t {o destroy}
