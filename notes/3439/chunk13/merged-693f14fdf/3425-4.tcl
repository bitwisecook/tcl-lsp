proc p {} {
    try {puts a; set z 1} on ok m {}
    puts $m
}
p
