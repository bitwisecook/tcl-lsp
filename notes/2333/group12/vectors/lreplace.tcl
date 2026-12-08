set r {}
foreach args {{{a b c} 5 6 x} {{a b c} 3 3} {{} 1 1 x} {{a b c} 2 1 x} {{a b c} end+2 end+3 x}} {
  set rc [catch {eval lreplace $args} m]
  lappend r [expr {$rc ? "$rc:$m:$::errorCode" : "$rc:$m"}]
}
puts [join $r |]
