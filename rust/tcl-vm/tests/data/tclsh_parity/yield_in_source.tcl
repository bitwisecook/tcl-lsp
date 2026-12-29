set dir /tmp
foreach name {TEMP TMPDIR} {if {[info exists env($name)]} {set dir $env($name)}}
set path [file join $dir tcl-parity-[expr {int(rand()*1e9)}]-[clock clicks]]
set f [open $path w]; puts $f {set v 1; set r [yield first]; append v $r; yield $v; set v done}; close $f
proc body {} {source $::path}
puts [catch {coroutine co body} m]$m
puts [catch {co X} m]$m
puts [catch {co Y} m]$m
puts [info commands co]
puts [catch {coroutine co source $path} m]$m
puts [catch {co X} m]$m
puts [catch {co Y} m]$m
proc b2 {} {set l {}; foreach x {1 2} {lappend l [source $::path]}; return $l}
puts [catch {coroutine co b2} m]$m
foreach x {a b c d e f} {puts [catch {co $x} m]$m}
set f [open $path w]; puts $f {puts [string equal [info script] $::path]; yield 1; puts [string equal [info script] $::path]; return ret; puts no}; close $f
puts [catch {coroutine co body} m]$m; puts [string equal [info script] $::path]
puts [catch {co X} m]$m; puts [string equal [info script] $::path]
set f [open $path w]; puts $f "yield 1\nerror oops"; close $f
puts [catch {coroutine co body} m]$m
puts [catch {co X} m]$m; puts [string map [list $path FILE] $errorInfo]
proc b3 {} {interp eval {} {yield 2}}
puts [catch {coroutine co b3} m]$m
interp create k
puts [catch {coroutine co k eval {error a}} m]$m
puts [catch {interp eval k {return x}} m]$m
puts [catch {k eval {return -code break x}} m]$m
puts [catch {k eval {return -level 2 x}} m]$m
puts [catch {k eval return} m]$m
puts [catch {k eval {return -code 7 -level 1 x}} m]$m
puts [catch {k eval {break}} m]$m
file delete $path
