puts [catch {string repeat abc 3} r]$r
puts [catch {string repeat abc 0} r]$r
puts [catch {string repeat abc -1} r]$r
puts [catch {string repeat x 2147483647000} r]
puts [catch {string repeat abc 99999999999999999999} r]$r
