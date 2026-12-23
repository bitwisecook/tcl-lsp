rename incr plus
rename plus add
proc p {} {
    set n 41
    catch {add n}
    puts $n
}
p
