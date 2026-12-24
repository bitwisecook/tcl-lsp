interp create c
proc drop {} {interp delete c}
if 0 {drop}
interp eval c {set y 1}
