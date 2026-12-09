set z [gets stdin]
if {$z eq "a"} {
    set ::z c
    if {$z eq "c"} { puts changed }
}
