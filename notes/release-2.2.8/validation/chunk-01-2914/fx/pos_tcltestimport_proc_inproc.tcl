package require tcltest
namespace import ::tcltest::*
proc Make {args} {return obj}
proc run {} {
    set q [Make new]
    puts $absent
}
run
