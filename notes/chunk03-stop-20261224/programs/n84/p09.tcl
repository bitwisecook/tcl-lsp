proc p {cmd} {
set a -2147483648
set b -2147483648
set c z
puts [catch {$cmd a 1} m]$m; puts [catch {$cmd b 2147483647} m]$m; puts [catch {expr {$a + 1}} m]$m; puts [catch {expr {$b * 3}} m]$m; puts [string length $a]$c
}
p incr
