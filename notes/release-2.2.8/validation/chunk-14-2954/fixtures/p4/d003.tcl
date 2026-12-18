set l {a b c}
set i 5
catch {unknowncmd {[lindex $l $i]}}
