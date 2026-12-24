interp create c
proc drop {} {interp delete c}
drop
interp eval c {set y 1}
