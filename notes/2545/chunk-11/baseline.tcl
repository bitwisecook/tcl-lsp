proc locals_for_info {y a} {set x 1; set b 2; return [info locals]}
puts [list locals [locals_for_info 4 5]]
proc public_array {} {
    array set a {x 1}
    foreach word {n} {puts [list dynamic [catch {array $word a} result] $result]}
    puts [list literal [catch {array n a} result] $result]
    puts [list another [catch {array a} result] $result]
    puts [list for [catch {array for {key value} a {list $key $value}} result] $result]
}
public_array
foreach command {::tcl::array::anymore ::tcl::array::default ::tcl::array::for ::tcl::array::set ::tcl::array::startsearch ::tcl::string::insert} {
    puts [list $command [llength [info commands $command]]]
}
