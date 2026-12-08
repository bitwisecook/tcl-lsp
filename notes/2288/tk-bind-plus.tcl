# Which Tk binding positions treat a leading + as "append"?
proc show {label got} { puts [format "%-22s %s" $label $got] }
set ::log {}
# bind (the #2288 historical shape)
frame .f
bind .f <Destroy> {lappend ::log first}
bind .f <Destroy> +[list lappend ::log second]
show "bind script" [bind .f <Destroy>]
destroy .f
show "bind handlers run" $::log
# canvas bind
canvas .c
.c create rectangle 0 0 1 1 -tags t
.c bind t <Button-1> {one}
.c bind t <Button-1> +two
show "canvas bind" [list [.c bind t <Button-1>]]
# text tag bind
text .t
.t tag bind t <Button-1> {one}
.t tag bind t <Button-1> +two
show "text tag bind" [list [.t tag bind t <Button-1>]]
# ttk::treeview tag bind
ttk::treeview .tv
.tv tag bind t <Button-1> {one}
.tv tag bind t <Button-1> +two
show "treeview tag bind" [list [.tv tag bind t <Button-1>]]
# eval: + is plain text
proc build {} { return {lappend ::log third} }
show "eval +\[build\]" [catch {eval +[build]} m]/$m
exit
