package require tcltest
namespace import ::tcltest::*
customMatch norm {apply {{e a} {expr {$e eq $a}}}}
puts [normalizeMsg " a  b"]
