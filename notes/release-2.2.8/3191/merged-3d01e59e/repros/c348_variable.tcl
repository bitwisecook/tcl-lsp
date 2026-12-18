namespace eval ns2 {variable n 0; proc ginc {} {variable n; incr n}; proc t {} {tailcall variable n}; proc q {} {t; set n 1; ginc; return $n}}
puts [ns2::q]
