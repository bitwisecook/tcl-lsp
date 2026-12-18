set l {a b c}
set i 5
try {} on error {} {puts {[lindex $l $i]}}
