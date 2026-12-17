package require tcltest
namespace import ::tcltest::*
proc Impl {args} {return obj}
interp alias {} Make {} Impl
proc run {} {
    set q [Make new]
    puts $absent
}
run
