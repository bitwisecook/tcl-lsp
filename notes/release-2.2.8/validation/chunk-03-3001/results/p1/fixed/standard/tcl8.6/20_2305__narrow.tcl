puts "FXMARK 20_2305__narrow"
set z [lindex $argv 0]
if {$z eq ""} {
    set ::z c
    if {$z eq "c"} {puts changed} else {puts same}
}
