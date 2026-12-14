proc q {} {return global}
proc ::apply#0 {} {return [q]}
puts [::apply#0]
if {[llength [info commands apply]]} {
    apply {{} {q}}
}
namespace eval ::worker {proc q {} {return worker}}
if {[llength [info commands apply]]} {
    puts [apply {{} {q} ::worker}]
} else {
    puts [namespace eval ::worker {q}]
}
