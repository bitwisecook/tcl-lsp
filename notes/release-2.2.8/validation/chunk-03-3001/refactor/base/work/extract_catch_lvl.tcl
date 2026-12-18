proc g {} {
    set x 1
    catch {puts [info level]}
    puts $x
}
g
