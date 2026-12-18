puts "FXMARK 19_2305__kcs-i230"
set z [gets stdin]
if {$z eq "a"} {
    set ::z c
    if {$z eq "c"} { puts changed }
}
