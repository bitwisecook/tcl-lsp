interp create child
interp alias child present {} list
foreach operation {
    {interp aliases child}
    {child aliases}
    {interp target {} foo}
    {interp target child present}
    {interp cancel child}
    {interp eval child {list ready}}
} {
    puts [list $operation [catch $operation result] $result]
}
