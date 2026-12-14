proc q {} {return global}
proc ::ordinary {} {return [q]}
puts [::ordinary]
if {[llength [info commands apply]]} {
    apply {{} {q}}
}
namespace eval ::worker {proc q {} {return worker}}
if {[llength [info commands apply]]} {
    puts [apply {{} {q} ::worker}]
} else {
    puts [namespace eval ::worker {q}]
}
