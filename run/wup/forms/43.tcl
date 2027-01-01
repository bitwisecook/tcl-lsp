proc p {} {
 global b
 unset -nocomplain b
 catch {vwait b}
 puts $b
}
after 1 {set b 1}
p
