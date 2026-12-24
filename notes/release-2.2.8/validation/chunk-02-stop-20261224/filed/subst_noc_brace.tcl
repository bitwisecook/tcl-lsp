proc p {} {
    subst -nocommands {{[set i 7]}}
    puts $i
}
p
