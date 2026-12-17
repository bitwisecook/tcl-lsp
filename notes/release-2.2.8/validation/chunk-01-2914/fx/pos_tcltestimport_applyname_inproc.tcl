package require tcltest
namespace import ::tcltest::*
apply {{n} {proc $n {args} {return obj}}} Make
proc run {} {
    set q [Make new]
    puts $absent
}
run
