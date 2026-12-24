puts [catch {info commands ::tcl::mathfunc::abs} m]:$m
puts [catch {namespace ensemble configure string -map} m]:[string length $m]
interp create i
i eval {proc f {} {error x}}
catch {i eval f}; puts $errorInfo
i alias g f2
puts [catch {i eval {g 1}} m]:$m
coroutine c apply {{} {interp alias {} y {} yield; y 1; return 2}}
puts [catch c m]:$m
proc bgerror m {puts bg$m; puts $::errorInfo}
after 0 {error late}
after 0 {return -code 7 z}
update
array set a {1 x 2 y}
set s [array startsearch a]; catch {set a(zz)}; puts [catch {array nextelement a $s} m]
puts [catch {array names a -exact 1} m]:$m
puts [catch {array names a -regexp {^[12]$}} m]:[lsort $m]
puts [regexp -all {\Aa} aaa]
puts [catch {regexp {(a} x} m]:$m
puts [catch {regexp {a**} x} m]:$m
puts [catch {{*}{puts
hi}} m]:$m
rename string str; puts [catch {str length} m]:$m
puts [catch {str foo x} m]:$m
