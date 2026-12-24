proc p {cmd} {
set a 9223372036854775808
set b 9223372036854775808
set c z
puts [catch {$cmd a 1} m]$m; puts [catch {$cmd b 2147483647} m]$m; puts [catch {expr {$a + 1}} m]$m; puts [catch {expr {$b * 3}} m]$m; puts [string length $a]$c
}
p incr
