# #3276: TclVM 8.5/8.6: `missing close-brace` for a multi-line bracket with a non-ASCII quoted word
set s [list "é {"
]
puts ok
