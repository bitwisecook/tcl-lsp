proc drop {} {interp delete c}
interp create c
drop
interp eval c {set y 1}
