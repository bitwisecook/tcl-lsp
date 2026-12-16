# child event pumped by the parent's update: default report keeps the "while executing" frame
interp create c
c eval {after 0 {error own-update}; update}
c eval {after 0 {error parent-update}}
update
puts done
