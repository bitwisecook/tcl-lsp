package require tcltest
namespace eval n {variable absent; proc Make {} {variable absent; set absent 1}}
n::Make
namespace eval n {puts $absent}
