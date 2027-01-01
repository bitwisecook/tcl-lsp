# #3536: `timerate`, with the measured numbers left out. 8.6 loads the command
# from its library at first use.
catch {namespace import ::tcl::unsupported::timerate}
proc shape {result} {
    set words {}
    foreach {number unit} $result {
        lappend words [string is double -strict $number] $unit
    }
    return $words
}
# The long limits keep the counts the same on a busy machine.
if {[catch {timerate {set x 1} 1000000000000 5} result]} {
    puts $result
    return
}
puts "[shape $result] count [lindex $result 2]"
puts [timerate {error never} 100 0]
puts [lindex [timerate {break}] 2]
puts [lindex [timerate {continue} 1000000000000 3] 2]
puts [shape [timerate -direct -- {set x 1} 100 2]]
puts [shape [timerate -overhead 1e6 {set x 1} 100 2]]
puts [shape [timerate -calibrate {} 5]]
puts [timerate -calibrate {} 0]
foreach words {
    {} {-direct} {-overhead 1} {-overhead x {}} {a 1 2 3} {x y} {x 1 y} {-calibrate}
} {
    puts "$words: [catch {eval timerate $words} message] $message"
}
catch {timerate -claibrate 10}
puts $errorInfo
catch {timerate {return -code 7 seven}} message options
puts "$message $options"
proc frames {} {
    timerate {set ::frame [info frame 0]} 1 1
    timerate {return early}
    return late
}
puts "[frames] $frame"
coroutine waiting apply {{} {
    catch {timerate {yield}} message
    puts $message
}}
