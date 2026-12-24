proc p {} {
    set i 1
    catch {foo} a($i)
    if {[array exists a]} {puts yes} else {puts no}
}
p
