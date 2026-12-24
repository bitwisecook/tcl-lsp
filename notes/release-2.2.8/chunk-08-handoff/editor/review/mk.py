import re,sys
src=open(sys.argv[1]).read()
new=open(sys.argv[2]).read()
i=src.index('CASES = ['); j=src.index('\ndef main')
open(sys.argv[3],'w').write(src[:i]+new+src[j:])
