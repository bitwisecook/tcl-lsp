proc p {} {
    set n 41
    try {error a} on error {m q} - on ok {n} {puts $n}
}
p
