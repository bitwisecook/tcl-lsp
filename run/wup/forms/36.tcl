namespace eval n {variable b}
proc n::p {} {
 variable b
 unset -nocomplain b
 catch {namespace eval ::n [list set b 1]}
 puts $b
}
n::p
