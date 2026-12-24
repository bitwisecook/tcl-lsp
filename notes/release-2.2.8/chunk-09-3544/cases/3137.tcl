package require Tk
ttk::style theme settings equilux {
    ttk::style map Treeview -background {{selected focus} #356893}
    set x 1
    puts $nope
}
ttk::style theme create foo -parent clam -settings {
    ttk::style configure . -bad $nope2
}
