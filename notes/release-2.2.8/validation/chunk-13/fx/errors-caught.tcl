# Error paths, caught: message and errorCode.
proc nonint {name} {set n abc; return [incr $name]}
proc nonint2 {name} {set n abc; set x [incr $name 2]; return $x}
proc nonint3 {name} {set n 4; return [incr $name xyz]}
proc nonintbare {name} {set n 1.5; incr $name; return ok}
proc arrname {name} {set a(k) 1; return [incr $name]}
proc arrname2 {name} {set a(k) 1; incr $name 2; return ok}
proc elemOfScalar {name} {set n 1; return [incr ${name}(k)]}
proc litnonint {} {set n abc; return [incr n]}
proc litarr {} {set a(k) 1; return [incr a]}
proc amtwide {name} {set n 1; return [incr $name 99999999999999999999999]}
proc readonly {} {set nm ::tcl_patchLevel; return [catch {incr $nm} r]}
foreach call {
    {nonint n} {nonint2 n} {nonint3 n} {nonintbare n} {arrname a} {arrname2 a}
    {elemOfScalar n} litnonint litarr {amtwide n}
} {
    set ::errorCode NONE
    set status [catch $call result]
    puts [list $call $status $result $::errorCode]
}
set n abc; set nm n
set ::errorCode NONE
puts [list top-nonint [catch {puts [incr $nm]} r] $r $::errorCode]
set a(k) 1; set nm a
set ::errorCode NONE
puts [list top-arr [catch {set x [incr $nm]} r] $r $::errorCode]
