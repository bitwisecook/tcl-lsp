package require tcltest
namespace import ::tcltest::*
namespace eval ns {}
proc ::ns::Make {args} {return obj}
proc run {} {
    set q [::ns::Make new]
    puts $absent
}
run
