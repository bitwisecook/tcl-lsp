# The error each command gives a word that is no boolean or number.
set f [open /dev/null]
proc t s { set ::errorCode NONE; puts [list $s [catch {uplevel #0 $s} r] $r $::errorCode] }
foreach s {{if x {}} {while x {}} {string is boolean x} {expr {!"x"}} {expr {"x" && 1}} {expr {bool("x")}} {clock format 0 -gmt x} {fconfigure $f -blocking x} {interp create -safe -- {a b c}} {info frame x} {string is boolean -strict {}} {lsort -integer {a b}} {for {} x {} {}} {expr {"x" ? 1 : 2}} {after x} {set q x; if $q {}} {set q x; if {$q} {}}} { t $s }
