oo::class create K {method alpha {} {return hit}}
oo::class create M {method alpha {} {return moved}}
oo::class create A {method alpha {} {return alias}}
namespace eval shim {}
K create ::shim::original
rename M Current
Current create ::shim::relocated
A create ::shim::aliased
proc uncalled {} {proc ::K args {}}
if {0} {proc K args {}}
catch {proc K {{a b c}} {}}
catch {proc K {} [error stop]}
catch {proc K {*}{ } {}}
catch {interp alias {} ::K {*}{ } list}
catch {set unused [proc K {*}{ } {}]}
set unused [expr {0 && [proc K args {}]}]
namespace eval app {
namespace path ::shim
puts [original alpha]
proc ::K args {}
puts [catch {original alpha} message]; puts $message
proc ::M args {}
puts [relocated alpha]
proc ::Current args {}
rename ::Current ::Latest
puts [catch {relocated alpha} message]; puts $message
puts [aliased alpha]
interp alias {} ::A {} list
puts [catch {aliased alpha} message]; puts $message
}
