proc variable_amount {} {
    set n 9223372036854775807
    set d 1
    puts "value=[incr n $d]"
}
proc literal_amount {} {
    set n 9223372036854775807
    puts "value=[incr n 1]"
}
puts [info patchlevel]
foreach proc_name {variable_amount literal_amount} {
    puts $proc_name
    foreach line [split [tcl::unsupported::disassemble proc $proc_name] \n] {
        if {[string match *incrScalar* $line]} { puts [string trim $line] }
    }
    $proc_name
}
