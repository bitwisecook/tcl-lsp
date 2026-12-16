proc dynamic {index} {lindex {a} $index}
proc bad_list {values} {lindex $values 0}
proc multi {index} {lindex {{a b}} 0 $index}
foreach call [list [list dynamic bogus] [list bad_list [format %c 123]] [list multi bogus]] {
    catch $call message options
    puts [list $call $message [dict get $options -errorcode]]
}
