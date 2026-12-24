interp create c
proc drop {} {interp delete c}
drop
while 1 {interp eval c {set y 1}; break}
