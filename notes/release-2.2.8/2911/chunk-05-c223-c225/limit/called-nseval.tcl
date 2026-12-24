interp create c
proc drop {} {interp delete c}
drop
namespace eval n {interp eval c {set y 1}}
