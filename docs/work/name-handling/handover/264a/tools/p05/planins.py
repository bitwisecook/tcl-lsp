import sys,re
src,block,out=sys.argv[1:4]
lines=open(src).read().split('\n')
start=next(i for i,l in enumerate(lines) if l.startswith('499. '))
end=start+1
while end<len(lines) and (lines[end].startswith('   ') or lines[end]==''):
    if lines[end]=='' and end+1<len(lines) and not lines[end+1].startswith('   '): break
    end+=1
# drop an earlier P05 block if present
blk=open(block).read().rstrip('\n').split('\n')
i=start+1; new=lines[:start+1]
while i<end:
    if 'package P05 of' in lines[i]:
        i+=1
        while i<end and lines[i].startswith('     '): i+=1
        continue
    new.append(lines[i]); i+=1
new+=blk+lines[end:]
open(out,'w').write('\n'.join(new))
print(start,end)
