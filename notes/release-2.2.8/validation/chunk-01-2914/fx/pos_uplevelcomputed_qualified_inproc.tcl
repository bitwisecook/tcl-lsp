set s {set zz 1}
uplevel #0 $s
namespace eval ns {}
proc ::ns::Make {args} {return obj}
proc run {} {
    set q [::ns::Make new]
    puts $absent
}
run
