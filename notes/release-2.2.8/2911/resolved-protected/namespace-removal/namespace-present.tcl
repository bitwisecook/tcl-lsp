namespace eval demo {
    set prefix ""
    catch {puts $prefix[interp create child]}
    puts [interp eval child {set x 1}]
}
