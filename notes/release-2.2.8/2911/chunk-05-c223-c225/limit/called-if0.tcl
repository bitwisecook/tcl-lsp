interp create c
proc drop {} {interp delete c}
drop
if 0 {interp eval c {set y 1}}
