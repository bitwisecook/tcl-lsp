proc p {} {
    try {set z 1} on ok m {puts $m}
    puts $m
}
p
