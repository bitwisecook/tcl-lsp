# #3247: Runtimes: stdin mode runs a command early when a bracketed {*}{…} list spans lines
puts [list {*}{a
b}]
puts done
