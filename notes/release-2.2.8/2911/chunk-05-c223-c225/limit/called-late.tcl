interp create c
proc drop {} {interp delete c}
interp eval c {set y 1}
drop
