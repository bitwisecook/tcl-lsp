proc p {} {
list [set a [gets stdin]] [set a {puts clean}]
eval $a
}
p
