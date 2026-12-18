set l {a b c}
set i 5
try {error x} on error {} {puts {[lindex $l $i]}}
