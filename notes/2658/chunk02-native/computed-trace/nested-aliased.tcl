proc clear_target {args} {upvar 1 target target; unset -nocomplain target}
set operation add
interp alias {} installTrace {} trace
list [installTrace $operation execution set leave clear_target]
proc p {} {
    upvar 0 target alias
    puts [list [set alias 7] $target]
}
p
