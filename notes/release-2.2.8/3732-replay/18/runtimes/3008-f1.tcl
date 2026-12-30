proc f {} {return [info frame -1]}
proc ren {} {rename ren ren2; puts [info frame 0]}
ren
proc del {} {rename del {}; puts [info frame 0]}
del
proc t {} {try {puts [info frame]; puts [info frame 0]} finally {}}
t
proc s {} {puts [subst {[info frame] [info frame 0]}]}
s
