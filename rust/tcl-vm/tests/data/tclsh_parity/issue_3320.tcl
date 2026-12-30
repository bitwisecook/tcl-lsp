# #3320: TclVM: errorInfo loses the message when `switch` in a `foreach` reads an unset variable
proc p {} {
    foreach n 7 {switch -- $q {a {puts a} default {puts b}}}
}
catch p
puts $::errorInfo
