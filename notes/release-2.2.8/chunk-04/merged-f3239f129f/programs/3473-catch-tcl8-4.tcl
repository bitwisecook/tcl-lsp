proc p {} {
catch {gets stdin a}
eval $a
}
p
