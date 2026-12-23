proc p {} {
    foreach n 7 {switch -- $q {a {puts a} default {puts b}}}
}
catch p
puts $::errorInfo
