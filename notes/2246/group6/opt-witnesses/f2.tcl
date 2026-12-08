proc p {} {
    set d 5
    puts [expr {$d * 2}]
    dict with d {}
    puts [expr {$d * 2}]
}
catch p msg
puts "msg=$msg"
