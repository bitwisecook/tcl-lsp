package require tcltest
namespace import ::tcltest::*
proc x {} {runAllTests [info nameofexecutable]}
