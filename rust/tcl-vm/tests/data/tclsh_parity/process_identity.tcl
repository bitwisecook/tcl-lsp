# #3562: `pid`, `info hostname`, `info nameofexecutable`, `info library` and the user's name
puts [string is integer -strict [pid]]
puts [expr {[pid] == [pid] && [pid] > 0}]
puts [catch {pid stdout} m]:$m
puts [catch {pid nosuch} m]:$m:$errorCode
puts [catch {pid a b} m]:$m
set f [open process_identity.tmp w]
puts [catch {pid $f} m]:$m
close $f
file delete process_identity.tmp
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
