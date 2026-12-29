proc p {} {
    set k 1
    puts [catch {array set k {a 1}} e]$e
}
p
