interp create c
proc drop {} {interp delete c}
drop
if 1 {interp eval c {set y 1}}
