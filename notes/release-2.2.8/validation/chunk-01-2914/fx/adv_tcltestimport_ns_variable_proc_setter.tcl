package require tcltest
namespace import ::tcltest::*
namespace eval n {variable absent; proc Make {} {variable absent; set absent 1}}
n::Make
puts $n::absent
