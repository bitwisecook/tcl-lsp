proc p {} {
    global prefix
    set prefix ""
    unset ::prefix
    catch {puts $prefix[interp create child]}
    puts [interp eval child {set x 1}]
}
p
