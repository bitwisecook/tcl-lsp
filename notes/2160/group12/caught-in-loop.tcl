set seen {}
foreach i {1 2 3} {
    set b [catch {list before [break] after} br]
    set c [catch {list before [continue] after} cr]
    lappend seen [list $i $b $br $c $cr]
}
puts [list inside $seen]
