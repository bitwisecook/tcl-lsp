# #3562: `pid`, `info hostname`, `info nameofexecutable`, `info library` and the user's name
puts [string is integer -strict [pid]]
puts [expr {[pid] == [pid] && [pid] > 0}]
puts [catch {pid stdout} m]:$m
puts [catch {pid nosuch} m]:$m:$errorCode
puts [catch {pid a b} m]:$m
set name /tmp/pid-parity-[expr {int(rand()*1e9)}]-[clock clicks]
set f [open $name w]
puts [catch {pid $f} m]:$m
close $f
file delete $name
puts [catch {pid $f} m]:[string equal $m "can not find channel named \"$f\""]
puts [string equal [info hostname] [info hostname]]
puts [expr {[info hostname] ne {}}]
puts [catch {info hostname x} m]:$m
puts [info exists tcl_platform(user)]
if {[info tclversion] eq "8.4"} {
    set user {}
    foreach name {LOGNAME USER} {
        if {[info exists env($name)]} {set user $env($name)}
    }
} else {
    set user [file attributes [pwd] -owner]
}
puts [string equal $tcl_platform(user) $user]
puts [catch {info nameofexecutable x} m]:$m
puts [file exists [info nameofexecutable]]
puts [catch {info library x} m]:$m
