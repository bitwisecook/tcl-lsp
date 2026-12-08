proc row {v amount} {
  set rc [catch {incr v $amount} m]
  if {$rc} { return "$rc:$m:[string trim [lindex [split $::errorInfo \n] 1]]" }
  return "$rc:$m"
}
set r {}
foreach {v a} {x abc 1 abc 1.5 abc x 2.5 1.5 2 1 2.5 1 99999999999999999999 9223372036854775807 1} {lappend r [row $v $a]}
puts [join $r |]
