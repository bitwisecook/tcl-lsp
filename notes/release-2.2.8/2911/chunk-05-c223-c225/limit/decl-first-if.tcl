proc drop {} {interp delete c}
interp create c
drop
if 1 {interp eval c {set y 1}}
