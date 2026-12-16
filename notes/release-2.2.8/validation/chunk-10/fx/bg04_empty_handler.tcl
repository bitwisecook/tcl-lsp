# handler set to an empty string / empty list
foreach h [list {} [list] { } "\t"] {
  set code [catch {interp bgerror {} $h} r]
  puts [list [string length $h] $code $r $::errorCode]
}
puts [list current [catch {interp bgerror {}} r] $r]
interp create c
puts [list child [catch {interp bgerror c {}} r] $r]
