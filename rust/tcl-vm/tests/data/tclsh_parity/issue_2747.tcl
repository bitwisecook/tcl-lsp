# #2747: Verify Tcl 9.0.5 interpreter state, alias errors and time-limit callbacks [open/null]
puts [encoding system]; encoding system iso8859-1
set c [interp create]; puts [encoding system]; puts [$c eval {encoding system}]
$c eval {encoding system utf-8}; puts [encoding system]
set env(FOO_X) 1; puts [$c eval {info exists env(FOO_X)}]; $c eval {unset env(FOO_X)}; puts [info exists env(FOO_X)]
set env(FOO_X) 2; puts [$c eval {set env(FOO_X)}]; unset env(FOO_X); puts [$c eval {info exists env(FOO_X)}]; puts [catch {unset env(FOO_X)} m]$m
set s [interp create -safe]
proc al args {error "boom" "INFO here" {AL CODE}}
$s alias al al
puts [$s eval {list [catch al m o] $m $::errorCode $::errorInfo [catch {dict get $o -errorcode} q] $q}]
puts [catch {$s eval al} m]; puts $m; puts $errorCode; puts $errorInfo
$c alias al al; puts [catch {$c eval {al}} m]$m|$errorCode|$errorInfo
if {[catch {$c limit time}]} exit
set i [interp create]
$i limit time -seconds [expr {[clock seconds]-1}] -command {puts cb;$i limit time -seconds {}}
puts [catch {$i eval {set x 0; while {$x<2000} {incr x}; set x}} m]$m
$i limit command -value [expr {[$i eval {info cmdcount}]+20}] -command {puts lim}
puts [catch {$i eval {while 1 {set a b; expr {1}; list}}} m]$m|$errorCode
