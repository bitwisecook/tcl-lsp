package require Tk
ttk::frame .main
ttk::label .main.packed
ttk::label .main.placed
ttk::label .main.gridded
ttk::label .missing.orphan
pack .main.packed
place .main.placed -x 2
grid .main.gridded
ttk::button $computed
