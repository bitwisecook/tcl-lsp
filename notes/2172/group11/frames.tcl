set c catch
foreach body [list \
    {set a 1; set x "} \
    "set a 1\nset x \"abc\ndef" \
    {set a 1; set x [foo bar} \
    "set a 1\nset x {abc def" \
    {set y "a"b} \
    {puts [list "oops]} \
    {puts [list a} \
    {set x "} \
] {
    set code [$c $body m]
    puts [list $code $m]
    puts $::errorInfo
    puts ----
}
catch {eval {set a 1; set x "}} m
puts $::errorInfo
puts ----
proc p {} {set a 1; set x "}
catch p m
puts $::errorInfo
