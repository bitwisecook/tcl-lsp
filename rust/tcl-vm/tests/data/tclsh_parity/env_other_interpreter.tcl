# `env` changed by another interpreter, read by name and through a link
proc c s {catch {uplevel #0 $s} m; puts "$s: $m"}
set ch [interp create]
foreach t {{info exists env(FX)} {set env(FX)} {set x $env(FX)} {array get env FX} {array names env FX} {append env(FX)} {incr env(FX) 0} {unset env(FX)} {array exists env} {array size env;info exists env(FX)} {catch {set env(FX)}; info exists env(FX)} {upvar 0 env(FX) y; info exists y} {upvar 0 env(FX) z; set z}} {
set env(FX) 1; $::ch eval {array names env; unset env(FX)}; c $t
catch {unset env(FX)}
set env(FX) 1; $::ch eval {set env(FX) 7}; c "$t"
$::ch eval {catch {unset env(FX)};set env(FX) 5}; c "$t" 
catch {$::ch eval {array names env; unset env(FX)}}; catch {unset env(FX)}
}
interp create -safe s
s eval {proc q {} {}}
puts [catch {s eval {set env(FX)}} m]$m
set ch [interp create]
set env(FX) 1; upvar 0 env(FX) z; puts a:$z
$ch eval {array names env; set env(FX) 7}; puts b:[catch {set z} m]$m; puts [set env(FX)]; puts b2:$z
$ch eval {unset env(FX)}; puts c:[catch {set z} m]$m; puts [catch {set env(FX)} m]$m
puts c2:[catch {set z} m]$m
$ch eval {set env(FX) 8};puts d:[catch {set z} m]$m; puts [catch {set env(FX)} m]$m;puts d:[catch {set z} m]$m
proc p {} {upvar #0 env(FX) q; $::ch eval {set env(FX) 9}; puts e:$q; $::ch eval {unset env(FX)}; puts e:[catch {set q} m]$m}
p
