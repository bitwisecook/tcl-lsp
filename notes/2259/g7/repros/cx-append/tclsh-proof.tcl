namespace eval ::ns {
    variable v 1
    proc p {} { set n ::ns:: ; append n v ; set $n 2 }
    proc q {} { foreach n {::ns::v} {} ; set $n 3 }
    proc r {} { set n other ; upvar #0 ::ns::v n ; set n 4 }
}
::ns::p; puts [set ::ns::v]
::ns::q; puts [set ::ns::v]
