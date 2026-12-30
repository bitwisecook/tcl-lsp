# #3561: the order `glob` gives, plain paths, `-types`, and what `file delete -force` names
set home [pwd]
set scratch /tmp/glob-parity-[expr {int(rand()*1e9)}]-[clock clicks]
file mkdir $scratch
cd $scratch
foreach f {gq_f1 gq_z.txt} {close [open $f w]}
file mkdir gq_d1/d2 gq_z
file link -symbolic gq_lk gq_d1
file mkdir gq_gone
file link -symbolic gq_dangling gq_gone
file delete gq_gone
file mkdir gq_d1/gone
file link -symbolic gq_d1/tl [file join [pwd] gq_d1 gone]
file delete gq_d1/gone
puts [glob gq_f* gq_d1*]
puts [glob gq_d1* gq_f* gq_z.*]
puts [glob gq_z.* gq_z gq_d1*]
puts [catch {glob gq_d1/d2} m]$m
puts [catch {glob -nocomplain gq_d1/d3} m]$m
puts [catch {glob gq_d1/d3 gq_d1/d2} m]$m
foreach types {d f l {d l} {f l} {d f} {d r}} {
    puts "$types: [lsort [glob -types $types gq_*]]"
}
puts [lsort [glob gq_*]]
puts [lsort [glob -directory gq_d1 *]]
puts [lsort [glob -tails -directory gq_d1 *]]
puts [glob -path gq_d1 *]
puts [glob {gq_{{f,d}1}}]
puts [glob {gq_{{d,f}1}}]
puts [lsort [glob -join gq_d1 *]]
file mkdir gq_k/in/deep
close [open gq_k/in/deep/f w]
puts [catch {file delete gq_k} m]$m
puts [catch {file delete -force gq_k} m]$m
puts [file exists gq_k]
puts [catch {glob gq_a* gq_b*} m]$m
puts [catch {glob gq_a*} m]$m
foreach f [glob gq_*] {file delete -force $f}
puts [glob -nocomplain gq_*]
cd $home
file delete -force $scratch
