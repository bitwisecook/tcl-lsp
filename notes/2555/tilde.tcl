foreach w [list ~ ~/x "" "|echo hi" ./|x] {
    if {[catch {file normalize $w} n]} { set n "ERR: $n" }
    puts "[list $w] -> [list $n]"
}
puts [list [file join [file normalize ""] foo_bar.txt]]
