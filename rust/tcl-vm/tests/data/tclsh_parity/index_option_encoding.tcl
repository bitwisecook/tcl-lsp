# `lsort` and `lsearch -index` encode, refuse and trace their path as each release does.
proc t {script} {
    set ::errorInfo {}
    set code [catch {uplevel #0 $script} result]
    puts [list $script $code $result $::errorInfo]
}
foreach i {-2 -1-1 end--1 end+1 end+2 -1 end-9 {} x {1 -2} {end+1 x} {0 1}} {
    t "lsort -index [list $i] {{1 . c} {2 . b} {3 . a}}"
    t "lsort -stride 2 -index [list $i] {a 2 b 1}"
    t "lsearch -index [list $i] {{1 . c} {2 . b} {3 . a}} 1"
}
t {lsort -index 0 "{b 1} {a 2} \\\{"}
