# `interp limit`: options, breaches, handlers and what a child inherits
if {$tcl_version < 8.5} exit
set i [interp create]
foreach s {{interp limit $i commands -value} {$i limit commands -value} {$i limit commands -value 1 -gran} {interp limit $i time -seconds 1 -sec} {interp limit $i commands -value x} {interp limit $i commands -value 5000000000} {interp limit $i commands -value -1} {interp limit $i commands -granularity 0} {interp limit $i commands -granularity 5000000000} {interp limit $i time -seconds -1} {interp limit $i time -milliseconds -1} {interp limit $i time -milliseconds 5} {interp limit $i time} {interp limit $i time -seconds {}} {interp limit $i time} {interp limit $i time -seconds {} -milliseconds 4} {interp limit $i time -milliseconds {}} {interp limit $i time -seconds 9999999999 -milliseconds 2500} {interp limit $i time} {interp limit $i time -sec} {interp limit $i time -m} {interp limit $i time -granularity 3 -command {foo bar}} {interp limit $i time} {interp limit $i time -command} {interp limit $i time -command {}} {interp limit $i time} {interp limit $i time -milliseconds {} -seconds {}} {interp limit $i time} {interp limit $i commands} {interp limit $i commands -value 100000 -command a} {interp limit $i commands} {interp limit $i commands -value {}} {interp limit $i commands} {interp limit {} commands} {interp limit {} foo} {interp limit $i foo} {$i limit foo} {interp limit nosuch time} {interp limit} {$i limit} {interp limit $i time -bogus} {interp limit $i time -bogus 1} {interp limit $i time -} {interp limit $i commands -gran 4 -value x} {interp limit $i commands} {interp limit $i commands -command {} -value {}} {interp limit $i time -seconds 0x10} {interp limit $i time} {interp limit $i time -seconds 1.5} {interp limit $i time -seconds {} -milliseconds {}}} {
 set ::errorCode NONE; set r [catch $s m]; puts "$s => $r $m [expr {$r?$::errorCode:{}}]"
}
interp delete $i
proc cb args {puts "cb $args"; incr ::n}
set i [interp create]
interp alias $i puts {} puts
$i eval {proc p n {set r 0;for {set k 0} {$k<$n} {incr k} {incr r [llength a]}; return $r}}
interp limit $i commands -value 500 -command {cb a b}
puts [catch {$i eval {p 10}} m]$m
puts [catch {$i eval {catch {p 100000} m; puts "caught $m"}} m]$m|$errorCode|$n
puts [catch {$i eval {set a 1}} m]$m|$n
puts [catch {$i eval {list a}} m]$m
puts [catch {$i eval {catch {list a}; puts x}} m]$m
interp limit $i commands -value {}
puts [catch {$i eval {list a}} m]$m
set n 0
proc more {} {global i n; incr n; interp limit $i commands -value [expr {[$i eval info cmdcount]+300}]; if {$n>5} {error nomore}}
interp limit $i commands -value 100 -command more
puts [catch {$i eval {p 100000}} m]$m|$n
proc bgerror m {puts "bg $m $::errorInfo"}
update
interp limit $i commands -value {} -command {}
interp limit $i commands -value 1
puts [catch {$i eval {try {p 100} finally {puts fin}}} m]$m
puts [catch {$i eval {if {[catch {p 100}]} {puts oops}}} m]$m
interp limit $i commands -value {}
puts [catch {$i eval {p 4000}} m]$m
interp limit $i time -seconds [expr {[clock seconds]-1}] -command {cb time; interp limit $i time -seconds {}}
puts [catch {$i eval {p 4000}} m]$m
interp limit $i time -seconds [expr {[clock seconds]-1}] -command {cb time}
puts [catch {$i eval {p 4000}} m]$m|$errorCode
puts [interp limit $i time -command]
interp limit $i time -seconds {}
interp limit $i time -seconds [expr {[clock seconds]+1}] -command {}
puts [catch {$i eval {while 1 {}}} m]$m|$errorCode
interp limit $i time -seconds [expr {[clock seconds]+1}]
puts [catch {$i eval {after 5000}} m]$m|$errorCode
interp limit $i time -seconds [expr {[clock seconds]+1}]
puts [catch {$i eval {vwait forever}} m]$m|$errorCode
interp delete $i; update
set i [interp create]
update
interp limit $i commands -value 100000 -granularity 5
$i eval {interp create k}; puts [$i eval {interp limit k commands}]
interp limit $i time -seconds 2000000000 -granularity 7; $i eval {interp create j}; puts [catch {$i eval {interp limit j time}} m]$m
