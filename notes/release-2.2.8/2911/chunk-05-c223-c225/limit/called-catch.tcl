interp create c
proc drop {} {interp delete c}
drop
catch {interp eval c {set y 1}} m; puts $m
