oo::configurable create T {
    property size
    method configure args { return own }
}
set o [T new]
puts [catch {$o configure -zz 1} m]:$m
