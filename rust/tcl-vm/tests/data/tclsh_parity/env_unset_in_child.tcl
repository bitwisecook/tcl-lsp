# What a variable of `env` says after another interpreter wrote or unset it.
set ch [interp create]
upvar 0 env(FX) z
set env(FX) 1
puts [catch {set z 5} m]$m; puts [$ch eval {array names env FX; catch {set env(FX)} m; set m}]
puts [catch {set env(FX)} m]$m
puts [catch {append z 5} m]$m; puts [$ch eval {catch {set env(FX)} m; set m}]
puts [catch {unset z} m]$m; puts [$ch eval {catch {set env(FX)} m; set m}]
puts [info exists env(FX)]
upvar 0 env e
set e(FX) 3;  puts [$ch eval {catch {set env(FX)} m; set m}]
$ch eval {set env(FX) 4}; puts $e(FX); puts $env(FX)
$ch eval {unset env(FX)}; puts [info exists e(FX)]; puts [catch {set e(FX)} m]$m; puts [info exists e(FX)]
proc p {} {upvar #0 env(FX) q; global env; set q 9; puts [$::ch eval {catch {set env(FX)} m; set m}]; $::ch eval {set env(FX) 10}; incr q; puts $q; puts $env(FX); $::ch eval {unset env(FX)}; puts [catch {incr q} m]$m; puts [catch {append q 1} m]$m; puts [catch {lappend q 1} m]$m}
p
proc g {} {global env; $::ch eval {set env(GX) 1}; puts $env(GX); $::ch eval {unset env(GX)};puts [catch {set env(GX)} m]$m;  puts [info exists env(GX)]; set k GX; puts [catch {set env($k)} m]$m; variable ::env; puts [array names env GX]}
g
