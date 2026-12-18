set l {a b c}
set i 5
try {puts {[lindex $l $i]}} on error {} {}
