set d [file dirname [info script]]
catch {source [file join $d none_such.tcl]}
namespace eval ns {}
proc ::ns::Make {args} {return obj}
proc run {} {
    set q [::ns::Make new]
    puts $absent
}
run
