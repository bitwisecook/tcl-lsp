package require tcltest
namespace import ::tcltest::*
if {[info commands Make] eq ""} {proc Make {args} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
