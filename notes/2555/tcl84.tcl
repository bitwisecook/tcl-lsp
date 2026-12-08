# tcl-dialect: tcl8.4
set base [file normalize [gets stdin]]
set f [open [file join $base out.txt] w]
close $f
