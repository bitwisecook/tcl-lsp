# #2949: `string first` and `string last` over repeated prefixes and their bounds.
foreach {needle subject} {
    aab aaaab aa aaaa b aaaa {} abc abc {} abcd abc abab abababab \u00e9a a\u00e9a\u00e9a
} {
    set needle [subst -nocommands -novariables $needle]
    set subject [subst -nocommands -novariables $subject]
    set out {}
    lappend out [string first $needle $subject] [string last $needle $subject]
    foreach at {-1 0 1 3 end end-1 99} {
        lappend out [string first $needle $subject $at] [string last $needle $subject $at]
    }
    puts $out
}
set long [string repeat a 200000]
set needle [string repeat a 50000]b
puts [string first $needle $long],[string first $needle $long$needle]
puts [string last b$needle $long],[string last $needle $needle$long]
# #2948: reading one character at a time does not read the whole string each time.
proc count {subject} {
    set seen 0
    for {set at 0} {$at < [string length $subject]} {incr at 400} {
        if {[string index $subject $at] == "a"} {incr seen}
        incr seen [string length [string range $subject $at $at]]
    }
    return $seen
}
puts [count $long]
