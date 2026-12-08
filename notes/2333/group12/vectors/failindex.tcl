set r {}
foreach v {12x 4294967296 99999999999999999999x { 12 x} abc 0x 0x1g 077 089 { -12} 9223372036854775808} {
  catch {unset f}
  set ok [string is integer -failindex f $v]
  lappend r $ok:[expr {[info exists f] ? $f : "-"}]
}
puts $r
