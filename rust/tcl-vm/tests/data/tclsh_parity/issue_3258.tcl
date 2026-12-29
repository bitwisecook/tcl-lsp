# #3258: `array names` rejects the `-exact`, `-glob` and `-regexp` modes in both runtimes
array set a {k 1 kk 2 {[k]} 3}
puts [array names a -exact k]
puts [array names a -regexp ^k$]
