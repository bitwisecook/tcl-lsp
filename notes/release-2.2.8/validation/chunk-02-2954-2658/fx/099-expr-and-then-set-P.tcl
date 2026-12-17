proc p {} {
expr {$z && [set z 1]}
}
p
