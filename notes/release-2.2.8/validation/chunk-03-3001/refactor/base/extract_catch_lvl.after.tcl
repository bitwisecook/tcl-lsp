proc extracted_proc {} {
    catch {puts [info level]}
}

proc g {} {
    set x 1
    extracted_proc
    puts $x
}
g
