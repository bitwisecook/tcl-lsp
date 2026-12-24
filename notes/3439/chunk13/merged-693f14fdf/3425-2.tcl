proc p {} {
    try {set z 1} on ok m {set y 1}
    puts $m
}
p
