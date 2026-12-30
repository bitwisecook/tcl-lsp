set x NaN
foreach e {{"NaN" || 2} {$x && 0} {$x + 1} {-$x} {abs($x)}} {
    puts "$e -> [catch {expr $e} m]:$m"
}
puts [catch {expr {"NaN" || 2}} m]:$m
puts [catch {expr {$x && 0}} m]:$m
puts [catch {expr {$x + 1}} m]:$m
puts [catch {expr {-$x}} m]:$m
puts [catch {expr {abs($x)}} m]:$m
