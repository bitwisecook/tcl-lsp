interp create c
proc drop {} {interp delete c}
drop
interp create c
if 1 {interp eval c {set y 1}}
