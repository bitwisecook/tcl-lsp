# What a delete callback can create in the namespace being deleted.
proc T {s} {set c [catch {uplevel #0 $s} m]; puts "$s -> $c $m"}
proc probe {ns} {
  T "namespace eval ${ns}::k1 {}"
  T "namespace exists ${ns}::k1"
  T "namespace eval ${ns} {set zz 1}"
  T "namespace exists ${ns}"
  T "proc ${ns}::k2::p {} {return p}"
  T "${ns}::k2::p"
  T "rename ::h1 ${ns}::k3::p"
  T "${ns}::k3::p"
  T "namespace exists ${ns}::k3"
  T "namespace children ${ns}"
  T "rename ::h2 ${ns}::k3::deep::p"
  T "${ns}::k3::deep::p"
  T "namespace eval ${ns}::k3 {set v 1}"
  T "set ${ns}::k3::v"
  T "set ${ns}::k3::w 3"
  T "set ${ns}::k9::w 3"
  T "proc ${ns}::k3::late {} {return late}"
  T "${ns}::k3::late"
  T "interp alias {} ${ns}::k4::a {} list"
  T "${ns}::k4::a x"
  T "coroutine ${ns}::k5::c apply {{} {yield 1}}"
  T "coroutine ${ns}::k3::c apply {{} {yield 1}}"
  T "${ns}::k3::c"
  T "rename ::h3 ${ns}::p"
  T "${ns}::p"
  T "namespace which -command ${ns}::k3::p"
  T "namespace origin ${ns}::k3::p"
  T "namespace children ${ns}::k3"
  T "namespace parent ${ns}::k3"
  T "namespace delete ${ns}::k3"
  T "${ns}::k3::p"
  T "namespace exists ${ns}::old"
}
proc h {} {foreach p {h1 h2 h3} {proc ::$p {} [list return $p]}}
h
namespace eval d1 {proc x {} {}; namespace eval old {proc y {} {}}}
trace add command d1::x delete {apply {{o n op} {probe ::d1}}}
proc gone {n args} {puts "gone $n"}
trace add command d1::x delete {apply {{o n op} {T {trace add command ::d1::k4::a delete gone}; T {proc ::d1::k7::p {} {}}}}}
namespace delete d1
foreach n {::d1 ::d1::k1 ::d1::k3 ::d1::k4 ::d1::k3::deep ::d1::old} {puts "$n [namespace exists $n]"}
foreach n {::h1 ::h2 ::h3 ::d1::k3::p ::d1::k3::deep::p ::d1::p} {puts "$n [catch $n m] $m"}
puts [catch {interp alias {} ::d1::k4::a} m],$m
namespace eval d1 {puts [namespace children],[info commands ::d1::*]}
namespace eval d1::k3 {puts [namespace children],[info commands ::d1::k3::*]}
h
namespace eval d2 {namespace eval old {}; proc go {} {namespace delete ::d2; probe ::d2}}
catch d2::go
foreach n {::d2 ::d2::k1 ::d2::k3 ::d2::k4 ::d2::k3::deep ::d2::old} {puts "$n [namespace exists $n]"}
foreach n {::h1 ::h2 ::h3 ::d2::k3::p ::d2::k3::deep::p ::d2::p} {puts "$n [catch $n m] $m"}
namespace eval d {variable v 1; variable a; array set a {x 1}; proc x {} {}; namespace eval kid {variable q 5}}
trace add variable ::d::v unset {apply {{a b c} {puts "unset [namespace exists ::d]"; T {set ::d::a(x)}; T {set ::d::nv 4}; T {set ::d::nv}}}}
trace add command ::d::x delete {apply {{o n op} {
  T {set ::d::v}; T {set ::d::z 9}; T {set ::d::z}; T {info exists ::d::z}; T {info exists ::d::nv}
  T {set ::d::kid::q}; T {set ::d::kid::r 3}; T {info vars ::d::kid::*}; T {array set ::d::arr {a 1}}; T {array get ::d::arr}
  T {trace add variable ::d::z unset {puts zgone;#}}; T {unset ::d::arr}; T {append ::d::z x}; T {lappend ::d::l x}; T {incr ::d::n}
  T {upvar #0 ::d::z ::zz; set ::zz}
}}}
namespace delete d
T {info vars ::d::*}; T {set ::d::z}; T {namespace exists ::d}; T {info exists ::zz}
