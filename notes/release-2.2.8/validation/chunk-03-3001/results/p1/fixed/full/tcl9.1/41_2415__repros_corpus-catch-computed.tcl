puts "FXMARK 41_2415__repros_corpus-catch-computed"
proc p {i} {
    set r [catch {$i parse x}]
    puts $ei
}
