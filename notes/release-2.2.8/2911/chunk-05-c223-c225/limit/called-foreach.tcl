interp create c
proc drop {} {interp delete c}
drop
foreach i {1} {interp eval c {set y 1}}
