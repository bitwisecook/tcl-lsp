set code [catch {
rename error saved_error; proc error args {return ok}; try {error fail} on error {} {set handled 1} finally {list $handled}
} value]
if {$code == 0} {puts $value} else {puts stderr $value; exit 1}
