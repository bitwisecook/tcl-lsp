proc p {k} { set a(x) 1; switch [info exists a($k)] {1 {puts yes} default {puts no}} }
p x
