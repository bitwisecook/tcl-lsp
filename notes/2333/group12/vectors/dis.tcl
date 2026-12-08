puts [tcl::unsupported::disassemble lambda {{v} {string is integer $v}}]
puts [tcl::unsupported::disassemble lambda {{v} {string is integer -strict $v}}]
foreach v {2147483647 4294967295 4294967296 -4294967295 9223372036854775807 18446744073709551615 18446744073709551616 0x7fffffff " 12 " 12x ""} {
  puts [list $v [apply {{v} {string is integer $v}} $v] [string is integer $v] [apply {{v} {string is integer -strict $v}} $v]]
}
