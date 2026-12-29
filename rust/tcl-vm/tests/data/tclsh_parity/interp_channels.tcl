set dir /tmp
foreach name {TEMP TMPDIR} {if {[info exists env($name)]} {set dir $env($name)}}
set path [file join $dir tcl-parity-[expr {int(rand()*1e9)}]-[clock clicks]]
interp create -safe s
foreach c {{puts hi} {puts stdout hi} {gets stdin} {eof stdin} {file channels} {fconfigure stdout} {close stdout} {flush stderr}} {
  puts [list $c [catch {interp eval s $c} m] $m]
}
puts [catch {interp share {} stdout s} m],$m
puts [catch {interp eval s {puts shared}} m],$m
puts [catch {interp eval s {close stdout}} m],$m
puts still
interp create u; puts [catch {interp eval u {puts trusted}} m],$m
set f [open $path w]
puts [catch {interp eval u [list puts $f x]} m],[string map [list $f F] $m]
interp share {} $f u; interp eval u [list puts $f one]; puts $f two
puts [catch {interp transfer {} $f s} m],[string map [list $f F] $m]
puts [catch {puts $f three} m],[string map [list $f F] $m]
puts [catch {interp eval s [list puts $f four]} m],$m
interp delete u; interp eval s [list close $f]
set f [open $path]; puts [read $f]; close $f
foreach c {{interp share} {interp share {} nochan s} {interp share {} stdout nope} {interp share nope stdout s} {interp transfer {} nochan s} {interp transfer {} stdout} {interp transfer a b c d}} {puts [list $c [catch $c m] $m]}
file delete $path
